//! Placeholder content copied from the design artboards.
//!
//! Everything here is fake data shown until the real subsystems land; each
//! item notes the milestone that replaces it.

use crate::state::{ConsoleKind, ConsoleLine};

// placeholder: sample-project file contents, shown until the Welcome screen in milestone 6
pub fn file_text(name: &str) -> &'static str {
    match name {
        "ThreadSolver.kt" => THREAD_SOLVER,
        "MazeRenderer.kt" => MAZE_RENDERER,
        "build.gradle.kts" => BUILD_GRADLE,
        "Main.kt" => MAIN_KT,
        _ => "",
    }
}

// placeholder: replaced by streamed `cargo run` output in milestone 4
pub fn run_console() -> Vec<ConsoleLine> {
    use ConsoleKind::*;
    vec![
        ConsoleLine::new(Dim, "> Task :compileKotlin UP-TO-DATE"),
        ConsoleLine::new(Dim, "> Task :run"),
        ConsoleLine::new(Normal, "Carving 64 x 48 maze with seed 42"),
        ConsoleLine::new(Normal, "Cells visited: 3072   dead ends: 211"),
        ConsoleLine::new(Normal, "Shortest path: 187 steps  (0,0) -> (63,47)"),
        ConsoleLine::new(Success, "BUILD SUCCESSFUL in 1s"),
        ConsoleLine::new(
            Warning,
            "warning: unused variable 'rng' in MazeRenderer.kt:42",
        ),
    ]
}

const THREAD_SOLVER: &str = r#"package dev.daedalus.maze

import kotlin.random.Random

/** Carves a perfect maze, then finds the shortest path through it. */
@JvmInline
class ThreadSolver(private val width: Int, private val height: Int) {

    private val cells = Array(height) { BooleanArray(width) }

    fun carve(seed: Long = 42L): Maze {
        val rng = Random(seed)
        val stack = ArrayDeque<Cell>()
        stack.addLast(Cell(0, 0))
        while (stack.isNotEmpty()) {
            val current = stack.last()
            val next = neighbours(current).shuffled(rng).firstOrNull { !it.visited }
            if (next == null) stack.removeLast() else carveTo(current, next)
        }
        return Maze(cells)
    }

    fun solve(from: Cell, to: Cell): List<Cell> =
        Bfs(cells).shortestPath(from, to)
}
"#;

const MAZE_RENDERER: &str = r#"package dev.daedalus.maze

class MazeRenderer(private val maze: Maze) {
    fun draw(out: Appendable) {
        for (row in maze.rows) {
            out.appendLine(row.joinToString("") { if (it) "  " else "██" })
        }
    }
}
"#;

const BUILD_GRADLE: &str = r#"plugins {
    kotlin("jvm") version "2.1.0"
    application
}

application {
    mainClass.set("dev.daedalus.maze.MainKt")
}
"#;

const MAIN_KT: &str = r#"package dev.daedalus.maze

fun main() {
    val maze = ThreadSolver(64, 48).carve(seed = 42L)
    println(MazeRenderer(maze))
}
"#;
