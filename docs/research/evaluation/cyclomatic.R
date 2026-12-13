# Read parsed function definitions. Never run or install the packages under study.
options(expressions = 30000)
args <- commandArgs(trailingOnly = TRUE)
root <- args[[1]]
if (length(args) > 1L) .libPaths(c(args[[2]], .libPaths()))
stopifnot(as.character(packageVersion("cyclocomp")) == "1.1.2")
files <- readLines(file.path(root, "paths.txt"), encoding = "UTF-8")
out <- file(file.path(root, "cyclomatic.csv"), "w", encoding = "UTF-8")
writeLines("path,line,column,cyclocomp", out)

score <- function(path) {
  lines <- readLines(file.path(root, "src", path), warn = FALSE, encoding = "UTF-8")
  tree <- parse(text = lines, keep.source = TRUE, encoding = "UTF-8")
  visit <- function(x) {
    if (is.call(x) && identical(x[[1L]], as.name("function"))) {
      sr <- x[[4L]]
      if (!is.null(sr)) {
        # srcref byte offsets avoid expanding tabs to the next tab stop.
        prefix <- charToRaw(enc2utf8(lines[[sr[[1]]]]))[seq_len(sr[[2]] - 1L)]
        col <- nchar(rawToChar(prefix), type = "chars") + 1L
        value <- cyclocomp::cyclocomp(x)
        writeLines(paste(encodeString(path, quote = '"'), sr[[1]], col, value, sep = ","), out)
      }
    }
    if (is.language(x) || is.pairlist(x) || is.expression(x)) {
      if (!is.symbol(x)) for (i in seq_along(x)) visit(x[[i]])
    }
  }
  visit(tree)
}

for (i in seq_along(files)) {
  if (i %% 100L == 0L) {
    message("Parsed ", i - 1L, " of ", length(files))
    flush(out)
  }
  score(files[[i]])
}
close(out)
