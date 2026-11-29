mod maze;

fn main() {
    let steps = maze::solve(64, 48);
    println!("Shortest path: {steps} steps");
}
