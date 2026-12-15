# Install the standalone knalr CLI for the current user.
(function() {
  version <- "0.5.0"
  checksums <- c(
    "knalr-linux-x86_64" = "510176da5d106e2ba13b83425ba94e4367bab05bdd2f736b06442ca9ef568e1c",
    "knalr-macos-arm64" = "6cd18768f5c0dab7e6faef63b7967c928bfb7113e47f44c8e6a6bacb40178e4e",
    "knalr-windows-x86_64.exe" = "de393e7b5d02e888f237f34e4d45cb158e82d0326da3f52beb0f11ff5a4cd0cf"
  )
  previous <- c(
    "knalr-linux-x86_64" = "01afd18f3e7d6e67a6efbdc18ad8d781254c5eb159eb20d48913906ebd08a963",
    "knalr-macos-arm64" = "655dc13d7d8e2fe8f061118e5b0b581c6a886dfba62581176191190a51f5b4d4",
    "knalr-windows-x86_64.exe" = "6a9dc26e218fcff76294b13f2ee7acc9adfa163af9f78ba355c76677aac2624b"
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
