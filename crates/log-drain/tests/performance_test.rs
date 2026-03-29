//! Performance and stress tests for log-drain

use log_drain::{Drain, JaccardDrain};

/// Test processing rate with many unique logs
#[test]
fn test_high_volume_unique_logs() {
    let mut drain = Drain::default_config().unwrap();

    let start = std::time::Instant::now();

    // Process 10,000 unique logs
    for i in 0..10_000 {
        let log = format!("Unique log entry number {} with random data {}", i, i * 7);
        drain.add_log_message(&log);
    }

    let elapsed = start.elapsed();

    // Should complete in reasonable time
    assert!(
        elapsed.as_secs() < 10,
        "Processing 10k logs took too long: {:?}",
        elapsed
    );

    // All logs should be clustered
    assert_eq!(drain.get_total_cluster_size(), 10_000);

    println!("Processed 10k unique logs in {:?}", elapsed);
}

/// Test processing rate with repeating patterns
#[test]
fn test_high_volume_repeating_patterns() {
    let mut drain = Drain::default_config().unwrap();

    let patterns = vec![
        "Connection established from IP address",
        "Connection closed from IP address",
        "Error occurred in module",
        "Warning detected in system",
        "Success operation completed",
    ];

    let start = std::time::Instant::now();

    // Process 50,000 logs with repeating patterns
    for i in 0..50_000 {
        let pattern = patterns[i % patterns.len()];
        let log = format!("{} {}", pattern, i);
        drain.add_log_message(&log);
    }

    let elapsed = start.elapsed();

    // Should complete quickly due to pattern matching
    assert!(
        elapsed.as_secs() < 10,
        "Processing 50k logs took too long: {:?}",
        elapsed
    );

    // Should have few clusters due to pattern repetition
    assert!(drain.id_to_cluster.len() <= 10);
    assert_eq!(drain.get_total_cluster_size(), 50_000);

    println!(
        "Processed 50k repeating logs in {:?}, {} clusters",
        elapsed,
        drain.id_to_cluster.len()
    );
}

/// Test JaccardDrain performance
#[test]
fn test_jaccard_performance() {
    let mut drain = JaccardDrain::default_config().unwrap();

    let start = std::time::Instant::now();

    // Process logs with varying lengths
    for i in 0..5000 {
        let log = match i % 5 {
            0 => format!("Short log {}", i),
            1 => format!("Medium length log entry {}", i),
            2 => format!("This is a longer log message with more words {}", i),
            3 => format!(
                "Very long log message with many different words and parameters {}",
                i
            ),
            _ => format!("Log {}", i),
        };
        drain.add_log_message(&log);
    }

    let elapsed = start.elapsed();

    assert!(elapsed.as_secs() < 10);
    assert!(drain.get_total_cluster_size() == 5000);

    println!("Jaccard processed 5k variable-length logs in {:?}", elapsed);
}

/// Test memory usage with bounded clusters
#[test]
fn test_memory_bounded() {
    let mut drain =
        Drain::new(4, 0.4, 100, Some(100), Vec::new(), "<*>".to_string(), true).unwrap();

    // Process many logs
    for i in 0..10_000 {
        let log = format!("Log pattern {} with data {}", i % 1000, i);
        drain.add_log_message(&log);
    }

    // Cache should be bounded
    assert!(drain.cluster_cache.as_ref().unwrap().len() <= 100);

    // But tree may have more entries
    println!(
        "Cache size: {}, Tree size: {}",
        drain.cluster_cache.as_ref().unwrap().len(),
        drain.id_to_cluster.len()
    );
}

/// Test matching performance after training
#[test]
fn test_match_performance() {
    let mut drain = Drain::default_config().unwrap();

    // Train on 1000 patterns
    for i in 0..1000 {
        let log = format!("Training log number {}", i);
        drain.add_log_message(&log);
    }

    // Now test matching performance
    let start = std::time::Instant::now();

    for i in 0..1000 {
        let log = format!("Training log number {}", i);
        let _ = drain.match_message(&log, "never");
    }

    let elapsed = start.elapsed();

    // 1000 matches should be fast
    assert!(elapsed.as_millis() < 1000);

    println!("1000 matches completed in {:?}", elapsed);
}

/// Test with real-world log size variations
#[test]
fn test_realistic_log_sizes() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate logs of different sizes
    let logs = vec![
        "x".repeat(10),
        "x".repeat(50),
        "x".repeat(100),
        "x".repeat(200),
        "x".repeat(500),
    ];

    for log in logs {
        drain.add_log_message(&log);
    }

    // Should handle all sizes
    assert!(drain.get_total_cluster_size() == 5);
}

/// Test concurrent-like access pattern (sequential simulation)
#[test]
fn test_access_pattern() {
    let mut drain = Drain::default_config().unwrap();

    // Simulate access pattern: train, match, train, match
    for i in 0..100 {
        // Train
        drain.add_log_message(&format!("New log {}", i));

        // Match previous
        if i > 0 {
            let _ = drain.match_message(&format!("New log {}", i - 1), "never");
        }
    }

    assert_eq!(drain.get_total_cluster_size(), 100);
}

/// Test edge cases
#[test]
fn test_edge_cases_performance() {
    let mut drain = Drain::default_config().unwrap();

    // Empty log
    drain.add_log_message("");

    // Single token
    drain.add_log_message("single");

    // Very long single line
    drain.add_log_message("a b c d e f g h i j k l m n o p q r s t u v w x y z");

    // Many spaces
    drain.add_log_message("multiple    spaces     between       words");

    assert!(drain.get_total_cluster_size() >= 1);
}
