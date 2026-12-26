//! Send a single JSON request over stdin, or use --stream to test mobile sessions.
use local_intelligence_retrieval::{dispatch, Retrieval};
use std::io::{self, BufRead, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--stream") {
        let retrieval = Retrieval::default();
        for line in io::stdin().lock().lines() {
            let response = retrieval.dispatch_in(&line?, "");
            println!("{}", serde_json::to_string(&response)?);
        }
    } else {
        let mut request = String::new();
        io::stdin().read_to_string(&mut request)?;
        println!("{}", dispatch(&request)?);
    }
    Ok(())
}
