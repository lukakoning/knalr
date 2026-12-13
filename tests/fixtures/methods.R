# Small executable examples of direct S3, S4 and S7 registration.
describe3 <- function(x) UseMethod("describe3")
describe3.record <- function(x) if (x$value > 0) "positive" else "other"

methods::setClass("Record4", slots = c(value = "numeric"))
methods::setGeneric("describe4", function(x) standardGeneric("describe4"))
methods::setMethod("describe4", signature(x = "Record4"), function(x) {
  if (x@value > 0) "positive" else "other"
})

Record7 <- S7::new_class(
  "Record7",
  properties = list(value = S7::class_double),
  validator = function(self) {
    if (length(self@value) != 1L) "expected one value"
  }
)
describe7 <- S7::new_generic("describe7", "x")
S7::method(describe7, Record7) <- function(x) {
  if (x@value > 0) "positive" else "other"
}

combine7 <- S7::new_generic("combine7", c("x", "y"))
S7::method(combine7, list(
  Record7, S7::class_double
)) <- function(x, y) if (y > 0) x@value + y else x@value
