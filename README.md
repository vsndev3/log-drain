# log-drain

<div align="center">

⚠️ **ALPHA STATUS** ⚠️

This project is in early development and **not ready for production use**.
APIs may change without notice.

</div>

Rust implementation of the Drain algorithm for online log template mining.

## Features

- **Drain Algorithm**: Efficient prefix tree-based log clustering
- **JaccardDrain**: Alternative similarity metric for variable-length logs
- **Masking**: Pre-process logs to mask IPs, numbers, and patterns
- **Persistence**: Save and load mined templates to files
- **Memory Bounded**: LRU cache for controlled memory usage

## Quick Start

Add to your `Cargo.toml`:

```toml
[dependencies]
log-drain = "0.1.0"
```

Usage:

```rust
use log_drain::Drain;

let mut drain = Drain::default_config()?;

// Add log messages
let result = drain.add_log_message("Connected to 192.168.1.1");
println!("Template: {}", result.cluster.get_template());
// Output: Connected to <*>

// Match without modifying
let matched = drain.match_message("Connected to 10.0.0.1", "never");
```

## Configuration

```rust
let drain = Drain::new(
    4,              // depth
    0.4,            // similarity threshold
    100,            // max children per node
    Some(1000),     // max clusters (None for unlimited)
    vec![],         // extra delimiters
    "<*>".to_string(), // parameter placeholder
    true,           // parameterize numeric tokens
)?;
```

## JaccardDrain

Better for variable-length log messages:

```rust
use log_drain::JaccardDrain;

let mut drain = JaccardDrain::default_config()?;
drain.add_log_message("check pass; user unknown");
drain.add_log_message("check pass; user Lisa");
```

## Masking

Pre-process logs before clustering:

```rust
use log_drain::{LogMasker, MaskingInstruction};

let instructions = vec![
    MaskingInstruction::new(r"\d+\.\d+\.\d+\.\d+", "IP")?,
    MaskingInstruction::new(r"\d+", "NUM")?,
];
let masker = LogMasker::new(instructions, "<", ">");

let masked = masker.mask("Connected to 192.168.1.1 port 8080");
// Output: Connected to <IP> port <NUM>
```

## Matching Strategies

- `"never"` - Fast tree search only (O(log n))
- `"fallback"` - Tree search + linear fallback
- `"always"` - Full search (accurate but slower)

## Tests

```bash
cargo test
```

## Credits

This implementation is based on the [Drain3](https://github.com/logpai/drain3) project:

- **Original Authors**: Pinjia He, Jieming Zhu, Zibin Zheng, Michael R. Lyu
- **Reference**: [Drain: An Online Log Parsing Approach with Fixed Depth Tree](http://jiemingzhu.github.io/pub/pjhe_icws2017.pdf) (ICWS 2017)
- **Python Implementation**: [drain3 by logpai](https://github.com/logpai/drain3)

The Drain algorithm was originally published by the LogPAI team. This Rust implementation adapts their work with idiomatic Rust patterns and performance optimizations.

## Project Structure

```
log-drain/
├── Cargo.toml              # Workspace definition
├── crates/
│   └── log-drain/          # Core log-drain library
│       ├── Cargo.toml
│       ├── src/
│       └── tests/
└── README.md
```

## License

MIT
