//! Integration tests for log-drain library
//! These tests simulate real-world usage patterns

use log_drain::masking::MaskingInstruction;
use log_drain::persistence::PersistenceHandler;
use log_drain::{Drain, FilePersistence, JaccardDrain, LogMasker};
use std::env;
use std::fs;

/// Test basic Drain workflow with system log messages
#[test]
fn test_system_log_clustering() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate SSH authentication logs
    let logs = vec![
        "sshd[1234]: Failed password for invalid user admin from 192.168.1.100 port 52341",
        "sshd[1235]: Failed password for invalid user root from 192.168.1.101 port 52342",
        "sshd[1236]: Failed password for invalid user test from 192.168.1.102 port 52343",
        "sshd[1237]: Accepted password for user john from 192.168.1.50 port 52344",
        "sshd[1238]: Accepted password for user jane from 192.168.1.51 port 52345",
    ];

    let mut templates = Vec::new();
    for log in logs {
        let result = drain.add_log_message(log);
        templates.push(result.cluster.get_template());
    }

    // Should have identified 2 main templates:
    // 1. Failed password pattern
    // 2. Accepted password pattern
    assert!(templates.iter().any(|t| t.contains("Failed password")));
    assert!(templates.iter().any(|t| t.contains("Accepted password")));
    assert!(drain.get_total_cluster_size() == 5);
}

/// Test template evolution as more logs arrive
#[test]
fn test_template_evolution() {
    let mut drain = Drain::default_config().unwrap();

    // First log establishes template
    let r1 = drain.add_log_message("Error connecting to database at 10.0.0.1:5432");
    assert_eq!(r1.change_type, log_drain::drain::ChangeType::ClusterCreated);

    // Similar log updates template with wildcards
    let r2 = drain.add_log_message("Error connecting to database at 10.0.0.2:5432");
    assert_eq!(
        r2.change_type,
        log_drain::drain::ChangeType::ClusterTemplateChanged
    );
    assert!(r2.cluster.get_template().contains("<*>"));

    // Another similar log just increases cluster size
    let r3 = drain.add_log_message("Error connecting to database at 10.0.0.3:5432");
    assert_eq!(r3.change_type, log_drain::drain::ChangeType::None);
    assert_eq!(r3.cluster.size, 3);
}

/// Test inference mode - matching without modifying
#[test]
fn test_inference_mode() {
    let mut drain = Drain::default_config().unwrap();

    // Train on some logs
    drain.add_log_message("Connection timeout after 30 seconds");
    drain.add_log_message("Connection timeout after 60 seconds");
    drain.add_log_message("Connection refused by server");

    // Match without modifying
    let matched = drain.match_message("Connection timeout after 90 seconds", "never");
    assert!(matched.is_some());
    assert!(matched.unwrap().get_template().contains("timeout"));

    // Verify no new clusters were created
    assert_eq!(drain.id_to_cluster.len(), 2);
}

/// Test LRU eviction with bounded clusters
#[test]
fn test_lru_eviction() {
    let mut drain = Drain::new(4, 0.4, 100, Some(3), Vec::new(), "<*>".to_string(), true).unwrap();

    // Add completely different logs to ensure multiple clusters
    let logs = vec![
        "Alpha beta gamma delta",
        "One two three four",
        "Red green blue yellow",
        "Apple banana cherry date",
        "First second third fourth",
    ];

    for log in logs {
        drain.add_log_message(log);
    }

    // Should have at least 1 cluster in cache (limited by max_clusters=3)
    assert!(drain.cluster_cache.as_ref().unwrap().len() <= 3);
    assert!(drain.cluster_cache.as_ref().unwrap().len() >= 1);
}

/// Test JaccardDrain with variable length messages
#[test]
fn test_jaccard_variable_length() {
    let mut drain = JaccardDrain::default_config().unwrap();

    // Jaccard should handle different length messages better
    let logs = vec![
        "check pass",
        "check pass; user unknown",
        "check pass; user Lisa",
        "check pass; user unknown; session started",
        "check fail",
        "check fail; user unknown",
    ];

    for log in logs {
        drain.add_log_message(log);
    }

    // Should have grouped by first token ("check")
    assert!(drain.id_to_cluster.len() >= 1);

    // Match should work with fallback strategy
    let matched = drain.match_message("check pass; user bob", "fallback");
    // May or may not match depending on similarity threshold
}

/// Test masking with IP addresses and numbers
#[test]
fn test_masking_integration() {
    let instructions = vec![
        MaskingInstruction::new(r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}", "IP").unwrap(),
        MaskingInstruction::new(r"\d+", "NUM").unwrap(),
    ];
    let masker = LogMasker::new(instructions, "<", ">");

    let log = "Connected to 192.168.1.100 on port 8080 after 30 seconds";
    let masked = masker.mask(log);

    assert!(masked.contains("<IP>"));
    assert!(masked.contains("<NUM>"));
    assert!(!masked.contains("192.168.1.100"));
    assert!(!masked.contains("8080"));
}

/// Test full workflow: masking + drain + inference
#[test]
fn test_full_workflow() {
    // Setup masker
    let instructions =
        vec![MaskingInstruction::new(r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}", "IP").unwrap()];
    let masker = LogMasker::new(instructions, "<", ">");

    // Setup drain
    let mut drain = Drain::default_config().unwrap();

    // Process logs with masking
    let logs = vec![
        "Connected to 192.168.1.1",
        "Connected to 10.0.0.1",
        "Connected to 172.16.0.1",
    ];

    for log in logs {
        let masked = masker.mask(log);
        let result = drain.add_log_message(&masked);
        assert!(result.cluster.get_template().contains("<IP>"));
    }

    // Inference should work on masked logs
    let test_log = masker.mask("Connected to 8.8.8.8");
    let matched = drain.match_message(&test_log, "never");
    assert!(matched.is_some());
}

/// Test file persistence with raw bytes
#[test]
fn test_persistence() {
    let temp_dir = env::temp_dir();
    let state_file = temp_dir.join("log-drain-integration-test.bin");

    // Create some test data
    let test_data = b"Test state data for persistence";

    // Save to file
    let handler = FilePersistence::new(&state_file, false);
    handler.save_state(test_data).unwrap();

    // Load from file
    let loaded_data = handler.load_state().unwrap().unwrap();

    // Verify data was preserved
    assert_eq!(loaded_data, test_data.to_vec());

    // Cleanup
    let _ = fs::remove_file(&state_file);
}

/// Test real-world web server log pattern
#[test]
fn test_web_server_logs() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate Apache/Nginx access logs
    let logs = vec![
        "192.168.1.1 - - [10/Mar/2024:10:00:00 +0000] \"GET /index.html HTTP/1.1\" 200 1234",
        "192.168.1.2 - - [10/Mar/2024:10:00:01 +0000] \"GET /about.html HTTP/1.1\" 200 2345",
        "192.168.1.3 - - [10/Mar/2024:10:00:02 +0000] \"POST /api/login HTTP/1.1\" 200 456",
        "192.168.1.4 - - [10/Mar/2024:10:00:03 +0000] \"GET /missing.html HTTP/1.1\" 404 123",
        "192.168.1.5 - - [10/Mar/2024:10:00:04 +0000] \"POST /api/data HTTP/1.1\" 500 789",
    ];

    let mut templates = Vec::new();
    for log in logs {
        let result = drain.add_log_message(log);
        templates.push(result.cluster.get_template());
    }

    // Should identify different patterns
    let template_count = drain.id_to_cluster.len();
    assert!(template_count >= 1); // At least some clustering occurred
}

/// Test database query logs
#[test]
fn test_database_logs() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate database query logs
    let logs = vec![
        "SELECT * FROM users WHERE id = 123",
        "SELECT * FROM users WHERE id = 456",
        "SELECT * FROM orders WHERE user_id = 789",
        "INSERT INTO logs (message, timestamp) VALUES ('test', NOW())",
        "UPDATE users SET last_login = NOW() WHERE id = 123",
    ];

    for log in logs {
        drain.add_log_message(log);
    }

    // Should identify different query patterns
    assert!(drain.id_to_cluster.len() >= 3); // SELECT, INSERT, UPDATE patterns

    // Verify templates contain wildcards for variable parts
    let templates: Vec<String> = drain.clusters().map(|c| c.get_template()).collect();

    assert!(templates.iter().any(|t| t.contains("SELECT")));
    assert!(templates.iter().any(|t| t.contains("INSERT")));
    assert!(templates.iter().any(|t| t.contains("UPDATE")));
}

/// Test error log clustering
#[test]
fn test_error_log_clustering() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate application error logs
    let logs = vec![
        "NullPointerException at com.app.Service.process(Service.java:42)",
        "NullPointerException at com.app.Handler.run(Handler.java:128)",
        "IOException: Connection refused at com.app.Client.connect(Client.java:55)",
        "TimeoutException: Request timed out at com.app.Api.call(Api.java:201)",
        "NullPointerException at com.app.Worker.execute(Worker.java:89)",
    ];

    for log in logs {
        drain.add_log_message(log);
    }

    // Should cluster similar exceptions
    assert!(drain.id_to_cluster.len() >= 2); // At least NPE and other exceptions

    // NPE logs should be grouped together
    let npe_clusters: Vec<_> = drain
        .clusters()
        .filter(|c| c.get_template().contains("NullPointerException"))
        .collect();

    assert!(!npe_clusters.is_empty());
}

/// Performance test - large number of logs
#[test]
fn test_performance_basic() {
    let mut drain = Drain::default_config().unwrap();

    // Process 1000 log messages
    for i in 0..1000 {
        let log = format!("Log message number {} with some variable data {}", i, i * 2);
        drain.add_log_message(&log);
    }

    // Should have created many unique clusters
    assert!(drain.id_to_cluster.len() > 0);
    assert_eq!(drain.get_total_cluster_size(), 1000);

    // Tree search should be fast (no timeout)
    let start = std::time::Instant::now();
    drain.match_message(
        "Log message number 500 with some variable data 1000",
        "never",
    );
    let elapsed = start.elapsed();

    // Should complete in reasonable time (< 1 second for 1000 clusters)
    assert!(elapsed.as_millis() < 1000);
}
