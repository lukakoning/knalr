testthat::test_that("R functions stay within the complexity limit", {
  testthat::skip_on_cran()
  knalr <- Sys.which("knalr")
  testthat::skip_if_not(nzchar(knalr), "knalr is not installed")

  source_dir <- testthat::test_path("..", "..", "R")
  sources <- list.files(source_dir, pattern = "[.][Rr]$")
  testthat::skip_if_not(length(sources) > 0L, "Package sources are unavailable")

  # This is an absolute limit for the whole package, including existing code.
  output <- suppressWarnings(system2(
    knalr,
    c("check", shQuote(source_dir), "--max-complexity", "15", "--fail"),
    stdout = TRUE,
    stderr = TRUE
  ))
  status <- attr(output, "status")
  testthat::expect_true(
    is.null(status) || status == 0L,
    info = paste(output, collapse = "\n")
  )
})
