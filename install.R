# Install the standalone knalr CLI for the current user.
(function() {
  version <- "0.4.0"
  checksums <- c(
    "knalr-linux-x86_64" = "01afd18f3e7d6e67a6efbdc18ad8d781254c5eb159eb20d48913906ebd08a963",
    "knalr-macos-arm64" = "655dc13d7d8e2fe8f061118e5b0b581c6a886dfba62581176191190a51f5b4d4",
    "knalr-windows-x86_64.exe" = "6a9dc26e218fcff76294b13f2ee7acc9adfa163af9f78ba355c76677aac2624b"
  )

  platform <- paste(Sys.info()[["sysname"]], R.version$arch)
  asset <- switch(platform,
    "Linux x86_64" = "knalr-linux-x86_64",
    "Darwin aarch64" =,
    "Darwin arm64" = "knalr-macos-arm64",
    "Windows x86_64" = "knalr-windows-x86_64.exe",
    stop("No knalr binary for ", platform, ". See docs/setup.md to build from source.")
  )
  sha256 <- function(file) {
    if ("sha256sum" %in% getNamespaceExports("tools")) {
      return(unname(tools::sha256sum(file)))
    }
    if (requireNamespace("digest", quietly = TRUE)) {
      return(digest::digest(file = file, algo = "sha256", serialize = FALSE))
    }
    stop('Install digest with install.packages("digest") or use R 4.5 or newer.')
  }

  install_binary <- function(exe, expected) {
    if (file.exists(exe)) {
      if (identical(sha256(exe), expected)) return(invisible(NULL))
      stop("A different file already exists at ", exe, ". Move it or set KNALR_INSTALL_DIR.")
    }
    url <- paste0("https://github.com/lukakoning/knalr/releases/download/v", version, "/", asset)
    temp <- tempfile("knalr-", tmpdir = dirname(exe))
    on.exit(unlink(temp), add = TRUE)
    status <- utils::download.file(url, temp, mode = "wb", quiet = TRUE)
    if (status != 0L || !identical(sha256(temp), expected)) {
      stop("Could not verify the knalr download. Installation stopped.")
    }
    if (!file.rename(temp, exe)) stop("Could not install knalr at ", exe)
  }

  windows <- .Platform$OS.type == "windows"
  default <- if (windows) {
    file.path(Sys.getenv("LOCALAPPDATA", path.expand("~")), "knalr", "bin")
  } else {
    "~/.local/bin"
  }
  bin <- Sys.getenv("KNALR_INSTALL_DIR", default)
  if (!nzchar(bin)) stop("KNALR_INSTALL_DIR is empty.")
  dir.create(bin, recursive = TRUE, showWarnings = FALSE)
  bin <- normalizePath(bin, mustWork = TRUE)
  exe <- file.path(bin, if (windows) "knalr.exe" else "knalr")
  install_binary(exe, checksums[[asset]])
  if (!windows && !Sys.chmod(exe, "0755")) stop("Could not make ", exe, " executable.")

  current <- normalizePath(Sys.which("knalr")[[1]], mustWork = FALSE)
  if (!identical(current, normalizePath(exe))) {
    Sys.setenv(PATH = paste(bin, Sys.getenv("PATH"), sep = .Platform$path.sep))
    message("Added to this R session. For future sessions and terminals, put this folder first on PATH:\n", bin)
  }
  message("knalr ", version, " is ready. Try system2(\"knalr\", \"check\")")
  invisible(exe)
})()
