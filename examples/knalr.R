# Optional R interface for the standalone CLI. Requires jsonlite.
knalr_check <- function(path = ".", text = NULL, max_complexity = NULL,
                        binary = Sys.which("knalr")) {
  if (!nzchar(binary)) stop("Install knalr or supply binary = '/path/to/knalr'.")
  if (!requireNamespace("jsonlite", quietly = TRUE)) stop("Install jsonlite first.")
  stopifnot(is.character(path), length(path) == 1L, !is.na(path))
  output <- tempfile()
  errors <- tempfile()
  input <- tempfile()
  on.exit(unlink(c(output, errors, input)), add = TRUE)
  args <- c("check", "--format=json", "--explain", "--fail")
  if (!is.null(max_complexity)) {
    stopifnot(is.numeric(max_complexity), length(max_complexity) == 1L,
              is.finite(max_complexity), max_complexity >= 0,
              max_complexity == floor(max_complexity))
    args <- c(args, paste0("--max-complexity=", format(max_complexity, scientific = FALSE)))
  }
  if (is.null(text)) {
    args <- c(args, "--", shQuote(path))
  } else {
    stopifnot(is.character(text), !anyNA(text))
    writeLines(enc2utf8(text), input, useBytes = TRUE)
    args <- c(args, "--stdin-filename", shQuote(path))
  }
  status <- system2(binary, args, stdin = if (is.null(text)) "" else input,
                    stdout = output, stderr = errors)
  if (!status %in% 0:2 || !isTRUE(file.size(output) > 0)) {
    stop("knalr failed (exit ", status, "). ", paste(readLines(errors, warn = FALSE), collapse = "\n"))
  }
  report <- jsonlite::read_json(output, simplifyVector = FALSE)
  if (report$schema_version != 2L) stop("Unsupported knalr JSON version.")
  if (status == 2L || length(report$errors)) {
    messages <- vapply(report$errors, function(e) {
      at <- if (is.null(e$at)) "" else paste0(":", e$at$line, ":", e$at$column)
      paste0(e$path, at, " ", e$message)
    }, character(1))
    stop("Incomplete knalr analysis\n", paste(messages, collapse = "\n"), call. = FALSE)
  }

  regions <- list(data.frame(id = integer(), path = character(), unit = character(),
                             name = character(), line = integer(), column = integer(),
                             score = integer(), limit = integer(), depth = integer()))
  points <- list(data.frame(id = integer(), line = integer(), column = integer(),
                            kind = character(), points = integer(), depth = integer()))
  for (file in report$files) {
    for (r in file$regions) {
      id <- length(regions)
      limit <- report$limits[[r$unit]]
      if (is.null(limit)) limit <- report$max_complexity
      regions[[id + 1L]] <- data.frame(
        id, path = file$path, unit = r$unit, name = r$name,
        line = r$at$line, column = r$at$column, score = r$score,
        limit, depth = r$max_depth
      )
      for (p in r$contributions) {
        points[[length(points) + 1L]] <- data.frame(
          id, line = p$at$line, column = p$at$column, kind = p$kind,
          points = p$points, depth = p$depth
        )
      }
    }
  }
  list(status = status, regions = do.call(rbind, regions),
       contributions = do.call(rbind, points), report = report)
}

expect_knalr <- function(path = "R", ...) {
  result <- knalr_check(path, ...)
  flagged <- subset(result$regions, score > limit)
  testthat::expect(result$status == 0L, paste(capture.output(print(flagged)), collapse = "\n"))
  invisible(result)
}

knalr_markers <- function(result) {
  r <- subset(result$regions, score > limit)
  data.frame(type = rep("warning", nrow(r)), file = r$path,
             line = r$line, column = r$column,
             message = sprintf("%s scored %d (limit %d)", r$name, r$score, r$limit))
}

knalr_editor <- function(...) {
  if (!requireNamespace("rstudioapi", quietly = TRUE) || !rstudioapi::isAvailable()) {
    stop("Open a document in RStudio and install rstudioapi.")
  }
  doc <- rstudioapi::getActiveDocumentContext()
  if (!nzchar(doc$path)) stop("Save the document once to establish its project path.")
  result <- knalr_check(doc$path, text = doc$contents, ...)
  rstudioapi::sourceMarkers("knalr", knalr_markers(result), autoSelect = "none")
  invisible(result)
}
