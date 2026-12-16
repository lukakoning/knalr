# Both installers are self-contained. Exercise the same PowerShell code in CI.
ps <- readLines("install.ps1")
r <- readLines("install.R")
start <- grep("^    function Add-KnalrUserPath", ps)
end <- min(which(seq_along(ps) > start & ps == "    }"))
helper <- paste(sub("^    ", "", ps[start:end]), collapse = "\n")
stopifnot(grepl(helper, paste(r, collapse = "\n"), fixed = TRUE))

initial <- Sys.getenv("PATH")
bin <- tempfile("a folder with spaces ")
Sys.setenv(KNALR_INSTALL_DIR = bin, KNALR_NO_MODIFY_PATH = "1")
source("install.R")
path <- Sys.which("knalr")[[1]]
stopifnot(identical(normalizePath(dirname(path)), normalizePath(bin)))
stopifnot(identical(
  system2("knalr", "--version", stdout = TRUE),
  "knalr 0.6.0"
))
args <- c("check", "docs/research/cases.R", "--fail", "--max-complexity", "6")
stopifnot(system2("knalr", args) == 0L)

old <- Sys.getenv("PATH")
source("install.R")
stopifnot(identical(old, Sys.getenv("PATH")))

if (.Platform$OS.type != "windows") {
  # Exercise a fresh install and a rerun without loading the saved PATH.
  home <- tempfile("R home ")
  dir.create(home)
  Sys.setenv(HOME = home)
  Sys.unsetenv(c("R_ENVIRON_USER", "KNALR_NO_MODIFY_PATH"))
  profile <- file.path(home, ".Renviron")
  stopifnot(identical(path.expand("~/.Renviron"), profile))
  Sys.setenv(PATH = initial)
  source("install.R")
  stopifnot(file.exists(profile))
  cat("KNALR_KEEP=yes", file = profile)
  for (i in 1:2) {
    Sys.setenv(PATH = initial)
    source("install.R")
  }
  Sys.setenv(PATH = initial)
  stopifnot(readRenviron(profile), Sys.getenv("KNALR_KEEP") == "yes")
  stopifnot(identical(
    normalizePath(Sys.which("knalr")[[1]]),
    normalizePath(path)
  ))
  stopifnot(
    sum(
      strsplit(Sys.getenv("PATH"), ":", fixed = TRUE)[[1]] == normalizePath(bin)
    ) ==
      1L
  )

  Sys.setenv(PATH = initial, R_ENVIRON_USER = file.path(home, "custom"))
  source("install.R")
  stopifnot(
    !file.exists(Sys.getenv("R_ENVIRON_USER")),
    Sys.which("knalr")[[1]] == path
  )
}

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
