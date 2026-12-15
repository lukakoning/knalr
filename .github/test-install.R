bin <- tempfile("a folder with spaces ")
Sys.setenv(KNALR_INSTALL_DIR = bin)
source("install.R")
path <- Sys.which("knalr")[[1]]
stopifnot(identical(normalizePath(dirname(path)), normalizePath(bin)))
stopifnot(identical(system2("knalr", "--version", stdout = TRUE), "knalr 0.4.0"))
args <- c("check", "docs/research/cases.R", "--fail", "--max-complexity", "6")
stopifnot(system2("knalr", args) == 0L)

old <- Sys.getenv("PATH")
source("install.R")
stopifnot(identical(old, Sys.getenv("PATH")))

# A second install must never overwrite another program.
writeLines("keep", path)
result <- tryCatch(source("install.R"), error = conditionMessage)
stopifnot(grepl("different file", result), identical(readLines(path), "keep"))

# A corrupt download must leave no executable behind.
bad <- tempfile()
Sys.setenv(KNALR_INSTALL_DIR = bad)
installer <- readLines("install.R")
corrupt <- gsub("[0-9a-f]{64}", strrep("0", 64), installer)
result <- tryCatch(eval(parse(text = corrupt)), error = conditionMessage)
stopifnot(grepl("Could not verify", result), length(list.files(bad)) == 0L)
