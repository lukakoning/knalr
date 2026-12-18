source("examples/knalr.R")
binary <- normalizePath(commandArgs(trailingOnly = TRUE)[1], mustWork = TRUE)
dir <- tempfile("R project ")
dir.create(dir)
writeLines("[limits]\nfunction=1", file.path(dir, "knalr.toml"))
path <- file.path(dir, "example file.R")
writeLines("f <- function(x) if(x) 1", path)
a <- knalr_check(dir, binary = binary)
b <- knalr_check(path, "f <- function(x) if(x) if(y) 1", binary = binary)
stopifnot(
  a$status == 0L, nrow(knalr_markers(a)) == 0L, a$regions$score == 1L,
  b$status == 1L, nrow(knalr_markers(b)) == 1L, b$regions$limit == 1L,
  sum(b$contributions$points) == 3L, all(b$contributions$id == b$regions$id),
  knalr_check(path, binary = binary)$status == 0L,
  knalr_check(path, "1", binary = binary)$status == 0L,
  knalr_check(path, "if(x) 1", max_complexity = 0, binary = binary)$status == 1L,
  inherits(try(knalr_check(path, "if(", binary = binary), silent = TRUE), "try-error"),
  inherits(try(knalr_check(binary = ""), silent = TRUE), "try-error")
)
expect_knalr(dir, binary = binary)
