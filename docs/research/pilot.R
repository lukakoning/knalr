# Small exploratory metric. Parse raw sources only, never source or load projects.
options(expressions = 30000)
call_name <- function(x) {
  if (is.call(x) && is.symbol(x[[1L]])) as.character(x[[1L]]) else ""
}
score_file <- function(file, pkg) {
  input <- parse(file, keep.source = TRUE, encoding = "UTF-8")
  output <- list()
  one <- function(
    body,
    sr = NULL,
    label = "<unlabelled>",
    level = -1L,
    formals = NULL
  ) {
    base <- nest <- logicals <- extra <- depth <- 0L
    walk <- function(x, d = 0L, name = "<unlabelled>", ladder = FALSE) {
      if (!is.call(x)) {
        return(invisible(NULL))
      }
      h <- call_name(x)
      if (h == "function") {
        one(x[[3L]], x[[4L]], name, level + 1L, x[[2L]])
      } else if (
        h %in%
          c("<-", "<<-", "=") &&
          length(x) == 3L &&
          (is.symbol(x[[2L]]) || is.character(x[[2L]]))
      ) {
        walk(x[[3L]], d, as.character(x[[2L]]))
      } else if (h %in% c("if", "for", "while", "repeat", "switch")) {
        base <<- base + 1L
        if (!ladder) {
          nest <<- nest + d
        }
        depth <<- max(depth, d + 1L)
        if (h == "if") {
          walk(x[[2L]], d)
          walk(x[[3L]], d + 1L)
          if (length(x) > 3L) {
            if (call_name(x[[4L]]) == "if") {
              walk(x[[4L]], d, ladder = TRUE)
            } else {
              extra <<- extra + 1L
              walk(x[[4L]], d + 1L)
            }
          }
        } else {
          for (j in seq_along(x)[-1L]) {
            walk(
              x[[j]],
              d + as.integer(h == "repeat" || j > (if (h == "for") 3L else 2L))
            )
          }
        }
      } else if (h %in% c("&&", "||")) {
        last <- ""
        ops <- function(y) {
          op <- call_name(y)
          if (op == "(") {
            ops(y[[2L]])
          } else if (op %in% c("&&", "||") && length(y) == 3L) {
            ops(y[[2L]])
            if (last != op) {
              logicals <<- logicals + 1L
            }
            last <<- op
            ops(y[[3L]])
          } else {
            walk(y, d)
          }
        }
        ops(x)
      } else {
        for (i in seq_along(x)) {
          walk(x[[i]], d)
        }
      }
      invisible(NULL)
    }
    for (i in seq_along(formals)) {
      walk(formals[[i]], name = names(formals)[[i]])
    }
    walk(body)
    if (!is.null(sr)) {
      output[[length(output) + 1L]] <<- list(
        package = pkg,
        file = basename(file),
        line = sr[[1]],
        col = sr[[5]],
        last = sr[[3]],
        name = label,
        level = level,
        score = base + nest + logicals + extra,
        control = base,
        nesting = nest,
        boolean = logicals,
        final_else = extra,
        max_depth = depth
      )
    }
  }
  for (i in seq_along(input)) {
    one(input[[i]])
  }
  output
}

# Pass a package root, a source directory, or individual R files.
# Output is a CSV on stdout. Example in PowerShell
#   Rscript --vanilla pilot.R ./R | Set-Content -Encoding utf8 -LiteralPath pilot-results.csv
args <- commandArgs(trailingOnly = TRUE)
if (!length(args)) {
  stop("Pass a package root, source directory, or R source file.")
}
rows <- list()
for (target in args) {
  path <- normalizePath(target, winslash = "/", mustWork = TRUE)
  if (dir.exists(path)) {
    folder <- if (dir.exists(file.path(path, "R"))) {
      file.path(path, "R")
    } else {
      path
    }
    files <- list.files(folder, pattern = "\\.[rR]$", full.names = TRUE)
    pkg <- if (basename(folder) == "R") {
      basename(dirname(folder))
    } else {
      basename(folder)
    }
  } else {
    files <- path
    pkg <- basename(dirname(path))
  }
  if (!length(files)) {
    stop("No R files at ", target)
  }
  found <- unlist(lapply(files, score_file, pkg = pkg), recursive = FALSE)
  rows <- c(rows, found)
}
if (length(rows)) {
  df <- as.data.frame(lapply(names(rows[[1]]), function(k) {
    unlist(lapply(rows, "[[", k))
  }))
  names(df) <- names(rows[[1]])
  write.csv(df, stdout(), row.names = FALSE)
} else {
  cat(
    "package,file,line,col,last,name,level,score,control,nesting,boolean,final_else,max_depth\n"
  )
}
