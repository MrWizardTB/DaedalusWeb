//! Source text used by unit tests (syntax, outline, index).

/// A Kotlin class with annotations, defaults and generics.
pub const KOTLIN_SAMPLE: &str = r#"package dev.daedalus.maze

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
