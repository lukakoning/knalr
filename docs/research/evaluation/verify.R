# Run only our own paired probes, never the downloaded sources.
# Run from the repository root with the usual R library on the search path.
probes <- new.env()
sys.source("docs/research/evaluation/patterns.R", probes)

values <- c(NA_real_, -1, 0:7, 0.5, 5.5)
expected <- probes$base_ifelse(values)
stopifnot(
  identical(expected, probes$dplyr_if_else(values)),
  identical(expected, probes$dt_fifelse(values)),
  identical(expected, probes$inside_mutate(data.frame(x = values))$y)
)

flags <- rep(list(c(FALSE, TRUE)), 3)
tests <- expand.grid(c(rep(list(c(FALSE, TRUE, NA)), 3), flags))
for (i in seq_len(nrow(tests))) {
  args <- unname(as.list(tests[i, ]))
  stopifnot(identical(
    do.call(probes$direct_boundary, args),
    do.call(probes$piped_boundary, args)
  ))
}

# Verify the scoped decisions for scalar nonmissing inputs.
cases <- expand.grid(rep(list(c(FALSE, TRUE)), 6))
names(cases) <- letters[1:6]
for (i in seq_len(nrow(cases))) {
  list2env(as.list(cases[i, ]), envir = probes)
  probes$ok <- TRUE
  stopifnot(
    identical(probes$nested(), probes$guards()),
    identical(probes$closure_map(1:2), probes$shorthand_map(1:2)),
    identical(probes$closure_map(1:2), probes$formula_map(1:2))
  )
}
cat("Passed", nrow(tests), "pipe cases,", nrow(cases), "guard/map cases and",
    length(values), "vector elements.\n")
