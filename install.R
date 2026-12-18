# Install the standalone knalr CLI for the current user.
(function() {
  version <- "0.7.0"
  checksums <- c(
    "knalr-linux-x86_64" = "80ef77fcb69bb0d2ccf6dfd42500c20a18c079a98394b1c30a4befd9cde6380d",
    "knalr-macos-arm64" = "6a7bcc57e9c196e8ccd29595eb141ad6f3c6055fce137befd5d85e319ad5d4fe",
    "knalr-windows-x86_64.exe" = "a7816e75976bd599f33a19661fc847e9e34c7a8540120c26a83208547b61e2a5"
  )
  previous <- c(
    "knalr-linux-x86_64" = "951920f40c295144677d642c186b403477169ec6c6628eb89971489bd251d778",
    "knalr-macos-arm64" = "1d626e752c374f696feece49bdaf86cd48310bad4197881966f09e318a812c5d",
    "knalr-windows-x86_64.exe" = "ada57521e9a9adb272782d974a8427685121efcb2cfc9de5f4ae3b248e1345b7"
  )

  platform <- paste(Sys.info()[["sysname"]], R.version$arch)
  asset <- switch(
    platform,
    "Linux x86_64" = "knalr-linux-x86_64",
    "Darwin aarch64" = ,
    "Darwin arm64" = "knalr-macos-arm64",
    "Windows x86_64" = "knalr-windows-x86_64.exe",
    stop(
      "No knalr binary for ",
      platform,
      ". See docs/setup.md to build from source."
    )
  )
  sha256 <- function(file) {
    if ("sha256sum" %in% getNamespaceExports("tools")) {
      return(unname(tools::sha256sum(file)))
    }
    if (requireNamespace("digest", quietly = TRUE)) {
      return(digest::digest(file = file, algo = "sha256", serialize = FALSE))
    }
    stop(
      'Install digest with install.packages("digest") or use R 4.5 or newer.'
    )
  }

  current_hash <- function(exe) {
    if (isTRUE(nzchar(Sys.readlink(exe), keepNA = TRUE))) {
      return(NA_character_)
    }
    if (!file.exists(exe)) {
      return(NULL)
    }
    if (!file_test("-f", exe)) {
      return(NA_character_)
    }
    sha256(exe)
  }

  install_binary <- function(exe, expected) {
    current <- current_hash(exe)
    if (identical(current, expected)) {
      return(invisible(NULL))
    }
    if (!is.null(current) && !identical(current, previous[[asset]])) {
      stop(
        "A different file already exists at ",
        exe,
        ". Move it or set KNALR_INSTALL_DIR."
      )
    }
    url <- paste0(
      "https://github.com/lukakoning/knalr/releases/download/v",
      version,
      "/",
      asset
    )
    temp <- tempfile(
      "knalr-",
      tmpdir = dirname(exe),
      fileext = if (windows) ".exe" else ""
    )
    on.exit(unlink(temp), add = TRUE)
    status <- utils::download.file(url, temp, mode = "wb", quiet = TRUE)
    if (status != 0L || !identical(sha256(temp), expected)) {
      stop("Could not verify the knalr download. Installation stopped.")
    }
    if (!windows && !Sys.chmod(temp, "0755")) {
      stop("Could not make ", temp, " executable.")
    }
    if (
      !identical(
        system2(temp, "--version", stdout = TRUE),
        paste("knalr", version)
      )
    ) {
      stop("Could not run the new knalr executable.")
    }
    if (!identical(current_hash(exe), current)) {
      stop("File changed during installation at ", exe)
    }
    if (!file.rename(temp, exe)) stop("Could not install knalr at ", exe)
  }

  persist_windows <- function(bin) {
    # Keep the PowerShell helper in sync with install.ps1. The path is data,
    # never part of the command, even when it contains spaces or quotes.
    script <- r"---(
function Add-KnalrUserPath($bin) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $old = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
        $paths = $machine + ';' + [Environment]::ExpandEnvironmentVariables($old)
        foreach ($dir in $paths -split ';') {
            if ($dir.Trim().Trim('"').TrimEnd('\') -eq $bin.TrimEnd('\')) { return }
        }

        $next = if ($old) { $old.TrimEnd(';') + ';' + $bin } else { $bin }
        if ($old -and $key.GetValueKind('Path') -eq 'ExpandString') {
            # Keep references such as %USERPROFILE% intact.
            $key.SetValue('Path', $next, 'ExpandString')
            Write-Output 'Added knalr to your user PATH. Sign out and back in if restarting your terminal is not enough.'
        } else {
            [Environment]::SetEnvironmentVariable('Path', $next, 'User')
            Write-Output 'Added knalr to your user PATH. Restart your terminal or editor to pick up the change.'
        }
    } finally {
        $key.Dispose()
    }
}
)---"
    shell <- file.path(
      Sys.getenv("SystemRoot"),
      "System32",
      "WindowsPowerShell",
      "v1.0",
      "powershell.exe"
    )
    old <- Sys.getenv("KNALR_INSTALL_DIR", unset = NA_character_)
    on.exit({
      if (is.na(old)) {
        Sys.unsetenv("KNALR_INSTALL_DIR")
      } else {
        Sys.setenv(KNALR_INSTALL_DIR = old)
      }
    })
    Sys.setenv(KNALR_INSTALL_DIR = bin)
    command <- c(
      "& {",
      "$ErrorActionPreference = 'Stop'",
      script,
      "Add-KnalrUserPath $env:KNALR_INSTALL_DIR",
      "}",
      ""
    )
    out <- suppressWarnings(system2(
      shell,
      c("-NoProfile", "-NonInteractive", "-Command", "-"),
      input = command,
      stdout = TRUE,
      stderr = TRUE
    ))
    if (!is.null(attr(out, "status"))) {
      stop("PowerShell could not update PATH.")
    }
    if (length(out)) message(paste(out, collapse = "\n"))
  }

  persist_r_path <- function(bin) {
    profile <- path.expand("~/.Renviron")
    linked <- isTRUE(nzchar(Sys.readlink(profile), keepNA = TRUE))
    if (nzchar(Sys.getenv("R_ENVIRON_USER")) || linked) {
      stop("A custom R environment file is in use.")
    }
    if (grepl('[\r\n"$\\\\]', bin)) {
      stop("This folder needs manual quoting.")
    }
    line <- sprintf('PATH="${PATH}:%s"', bin)
    if (file.exists(profile)) {
      if (!file_test("-f", profile)) {
        stop("~/.Renviron isn't a regular file.")
      }
      if (line %in% readLines(profile, warn = FALSE)) return(invisible(NULL))
    }
    cat("\n# knalr\n", line, "\n", file = profile, append = TRUE, sep = "")
    message("Added knalr to ~/.Renviron for future R sessions.")
  }

  update_path <- function(bin, exe) {
    if (grepl(.Platform$path.sep, bin, fixed = TRUE)) {
      message(
        "This folder contains a PATH separator. Choose a different KNALR_INSTALL_DIR."
      )
      return(invisible(NULL))
    }
    current <- normalizePath(Sys.which("knalr")[[1]], mustWork = FALSE)
    available <- identical(current, normalizePath(exe))
    if (!available) {
      dirs <- strsplit(Sys.getenv("PATH"), .Platform$path.sep, fixed = TRUE)[[
        1
      ]]
      Sys.setenv(
        PATH = paste(c(bin, dirs[dirs != bin]), collapse = .Platform$path.sep)
      )
      message("Added knalr to this R session.")
    }
    if (Sys.getenv("KNALR_NO_MODIFY_PATH") == "1") {
      return(invisible(NULL))
    }
    tryCatch(
      {
        if (windows) {
          persist_windows(bin)
        } else if (!available) {
          persist_r_path(bin)
        }
      },
      error = function(e) {
        message(
          conditionMessage(e),
          "\nFor future sessions, add this folder to PATH:\n",
          bin
        )
      }
    )
  }

  windows <- .Platform$OS.type == "windows"
  default <- if (windows) {
    file.path(Sys.getenv("LOCALAPPDATA", path.expand("~")), "knalr", "bin")
  } else {
    "~/.local/bin"
  }
  bin <- Sys.getenv("KNALR_INSTALL_DIR", default)
  if (!nzchar(bin)) {
    stop("KNALR_INSTALL_DIR is empty.")
  }
  dir.create(bin, recursive = TRUE, showWarnings = FALSE)
  bin <- normalizePath(bin, mustWork = TRUE)
  exe <- file.path(bin, if (windows) "knalr.exe" else "knalr")
  install_binary(exe, checksums[[asset]])
  if (!windows && !Sys.chmod(exe, "0755")) {
    stop("Could not make ", exe, " executable.")
  }

  output <- system2(exe, "--version", stdout = TRUE)
  if (!identical(output, paste("knalr", version))) {
    stop("Could not run ", exe)
  }
  update_path(bin, exe)
  message("Installed knalr ", version, " in ", bin)
  invisible(exe)
})()
