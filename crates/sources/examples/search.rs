//! One real free discovery search, printed with its unverified-lead labels.
//!
//! `cargo run -p answergraph-sources --example search -- "Canon EOS R50 price and review"`
//!
//! This performs a real network call to Exa's keyless free endpoint; it is not a test.

use answergraph_sources::search::web_search;

#[tokio::main]
async fn main() {
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let query = query.trim();
    if query.is_empty() {
        eprintln!("usage: cargo run -p answergraph-sources --example search -- <query>");
        std::process::exit(2);
    }

    println!("QUERY  {query}");
    println!("SOURCE Exa web_search_exa (official keyless free MCP), max 5 results");
    match web_search(query).await {
        Ok(results) if results.is_empty() => {
            println!("RESULT valid search, no matches");
        }
        Ok(results) => {
            println!(
                "RESULT {} unverified discovery leads, observed at {}",
                results.len(),
                results[0].observed_at
            );
            for (index, result) in results.iter().enumerate() {
                println!();
                println!("[{}] {}", index + 1, result.title);
                println!("    {}", result.url);
                println!("    {}", result.text.replace('\n', "\n    "));
                println!(
                    "    UNVERIFIED DISCOVERY LEAD - not a verified spec, price or stock statement"
                );
            }
        }
        Err(error) => {
            eprintln!("SEARCH FAILED: {error}");
            std::process::exit(1);
        }
    }
}
