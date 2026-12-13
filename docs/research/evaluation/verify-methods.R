# Smoke-test our own S3, S4 and S7 examples. No package sources are loaded.
source("tests/fixtures/methods.R")
for (n in c(-1, 0, 1)) {
  x3 <- structure(list(value = n), class = "record")
  x4 <- methods::new("Record4", value = n)
  x7 <- Record7(value = n)
  stopifnot(
    identical(describe3(x3), describe4(x4)),
    identical(describe4(x4), describe7(x7)),
    combine7(x7, 2) == n + 2,
    combine7(x7, -1) == n
  )
}
bad <- try(Record7(value = c(2, 3)), silent = TRUE)
stopifnot(inherits(bad, "try-error"))
cat("S3, S4 and S7 dispatch passed with S7", as.character(packageVersion("S7")), "\n")
