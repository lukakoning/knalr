nested <- function(a, b, c) {
  if (a) {
    if (b) {
      if (c) return(TRUE)
    }
  }
  FALSE
}

guards <- function(a, b, c) {
  if (!a) return(FALSE)
  if (!b) return(FALSE)
  if (!c) return(FALSE)
  TRUE
}

chain <- function(a, b, c) a && b && c

alternate <- function(a, b, c) a && b || c

extract <- function(a, b, c) {
  if (a) return(helper(b, c))
  FALSE
}

helper <- function(b, c) {
  if (b) {
    if (c) return(TRUE)
  }
  FALSE
}

silence <- function(fn) {
  tryCatch(fn(), error = function(e) NULL)
}

copied <- function(a, b, c) {
  if (!a) return(FALSE)
  if (!b) return(FALSE)
  if (!c) return(FALSE)
  TRUE
}
