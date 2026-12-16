# How knalr scores R code

The examples on this page show how knalr measures cognitive
complexity in R and how its scores compare with jarl's.

knalr gives more weight to nested checks to reflect how many
conditions a reader has to keep in mind at once.
[jarl's cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
estimates the number of paths through a function. Both versions of
the [CSV import](#nested-conditions-and-early-returns) check the same
conditions, but one has four levels of nesting and the other has two.

knalr also accounts for R-specific patterns to avoid missing
decisions or inflating scores. For example, it recognises
[nested conditions in dplyr](#vectorised-choices) and scores each
[Shiny output](#shiny) and each [testthat test](#testthat) separately.

Each example shows the output of `knalr check --explain` without the
file summary. By default, `knalr check` only reports scores above 15.

The examples use the development version of knalr and jarl 0.7.1.
The [data transformation counts](#pipes-and-data-transformations)
require a newer build than knalr 0.5.0.

This page shows **0** wherever jarl reported no score [with its limit set to 1](research/jarl.toml).

## Nested conditions and early returns

An orders file arrives each morning. Until it arrives, `read_orders()`
returns `NULL`. Once it arrives, the function checks the columns,
optionally filters for paid orders and checks the remaining IDs.

```r
read_orders <- function(path, paid_only = FALSE) {
  if (file.exists(path)) {
    orders <- read.csv(path)
    if (all(c("id", "amount") %in% names(orders))) {
      if (paid_only) {
        if ("paid" %in% names(orders)) {
          orders <- orders[orders$paid %in% TRUE, , drop = FALSE]
        } else {
          stop("Missing paid column")
        }
      }
      if (anyNA(orders$id) || anyDuplicated(orders$id)) {
        stop("Missing or duplicate order ID")
      }
      return(orders)
    } else {
      stop("Missing id or amount")
    }
  }
  NULL
}
```

```text
orders.R:1:16  read_orders
  Cognitive complexity 16 exceeds the limit of 15  (21 lines, depth 4)
   2 | if (file.exists(path)) {
     | ^^ +1  if
     | …
   4 |   if (all(c("id", "amount") %in% names(orders))) {
     |   ^^ +2  if inside if at 2:3
   5 |     if (paid_only) {
     |     ^^ +3  if inside if at 4:5
   6 |       if ("paid" %in% names(orders)) {
     |       ^^ +4  if inside if at 5:7
     | …
   8 |       } else {
     |         ^^^^ +1  else inside if at 5:7
     | …
  12 |     if (anyNA(orders$id) || anyDuplicated(orders$id)) {
     |     ^^ +3  if inside if at 4:5
     |                          ^^ +1  || inside if at 4:5
     | …
  16 |   } else {
     |     ^^^^ +1  else inside if at 2:3
```

knalr flags `read_orders()` at **16**, just over the default limit of
15. jarl scores it **8**.

Each `if` adds 1 point plus one per level of nesting. By the time
the function checks for a `paid` column on line 6, three other
checks have already passed. That gives this line 4 points.
The `5:7` points to the enclosing `if` on line 5, column 7.

The rewrite handles a missing file or column immediately. Only the
`paid` column check needs to stay inside `if (paid_only)`.

```r
read_orders <- function(path, paid_only = FALSE) {
  if (!file.exists(path)) return(NULL)
  orders <- read.csv(path)
  if (!all(c("id", "amount") %in% names(orders))) {
    stop("Missing id or amount")
  }

  if (paid_only) {
    if (!"paid" %in% names(orders)) stop("Missing paid column")
    orders <- orders[orders$paid %in% TRUE, , drop = FALSE]
  }
  if (anyNA(orders$id) || anyDuplicated(orders$id)) {
    stop("Missing or duplicate order ID")
  }
  orders
}
```

```text
orders.R:1:16  read_orders
  Cognitive complexity 7  (16 lines, depth 2)
   2 | if (!file.exists(path)) return(NULL)
     | ^^ +1  if
     | …
   4 | if (!all(c("id", "amount") %in% names(orders))) {
     | ^^ +1  if
     | …
   8 | if (paid_only) {
     | ^^ +1  if
   9 |   if (!"paid" %in% names(orders)) stop("Missing paid column")
     |   ^^ +2  if inside if at 8:3
     | …
  12 | if (anyNA(orders$id) || anyDuplicated(orders$id)) {
     | ^^ +1  if
     |                      ^^ +1  ||
```

knalr's score drops **from 16 to 7**. The `paid` check now costs
2 points. Neither `return()` nor `stop()` adds points in knalr.
jarl scores both versions **8** because they check the same
conditions and each has one explicit `return()`.

## Loops

A loop adds a level of nesting. `break` and `next` add no points.

### `for` loops

This loop keeps a running count of late deliveries and skips missing
values.

```r
count_late <- function(days) {
  n <- 0L
  for (day in days) {
    if (!is.na(day)) {
      if (day > 0) n <- n + 1L
    }
  }
  n
}
```

```text
late.R:1:15  count_late
  Cognitive complexity 6  (9 lines, depth 3)
  3 | for (day in days) {
    | ^^^ +1  for
  4 |   if (!is.na(day)) {
    |   ^^ +2  if inside for at 3:3
  5 |     if (day > 0) n <- n + 1L
    |     ^^ +3  if inside if at 4:5
```

`sum()` counts the `TRUE` values directly.

```r
count_late <- function(days) {
  sum(days > 0, na.rm = TRUE)
}
```

```text
late.R:1:15  count_late
  Cognitive complexity 0  (3 lines, depth 0)
```

Replacing the loop with `sum()` brings knalr's score **from 6 to 0**
and jarl's **from 7 to 0**.

In the [monthly sales example](../README.md#example), the loop stays.
Skipping unsuitable files with `next` removes two levels of nesting.
knalr's score drops **from 16 to 9** while jarl scores both versions
**10**.

### `while` and `repeat` loops

With `while`, the stopping condition is visible at the top. Each page
of results supplies the URL for the next page.

```r
read_pages <- function(url) {
  pages <- list()
  while (!is.null(url)) {
    page <- fetch_page(url)
    pages[[length(pages) + 1L]] <- page$rows
    url <- page$next_url
  }
  dplyr::bind_rows(pages)
}
```

```text
pages.R:1:15  read_pages
  Cognitive complexity 1  (9 lines, depth 1)
  3 | while (!is.null(url)) {
    | ^^^^^ +1  while
```

With `repeat`, the stopping condition can be anywhere. Here the
function has to read a batch before it knows whether to stop.

```r
read_batches <- function(con) {
  repeat {
    lines <- readLines(con, n = 1000)
    if (!length(lines)) break
    save_batch(lines)
  }
}
```

```text
batches.R:1:17  read_batches
  Cognitive complexity 3  (7 lines, depth 2)
  2 | repeat {
    | ^^^^^^ +1  repeat
    | …
  4 |   if (!length(lines)) break
    |   ^^ +2  if inside repeat at 2:3
```

knalr scores `read_pages()` **1** and `read_batches()` **3** because
the second loop needs a nested `if`. jarl scores `read_pages()` **3**
and `read_batches()` **4**.

## `else if` and `else`

This function chooses a reader based on the file extension. Each
`else if` and the final `else` add one point at the same depth.

```r
read_table <- function(path) {
  ext <- tolower(tools::file_ext(path))
  if (ext == "csv") {
    read.csv(path)
  } else if (ext == "tsv") {
    read.delim(path)
  } else if (ext == "rds") {
    readRDS(path)
  } else {
    stop("Unknown file type")
  }
}
```

```text
import.R:1:15  read_table
  Cognitive complexity 4  (12 lines, depth 1)
  3 | if (ext == "csv") {
    | ^^ +1  if
    | …
  5 | } else if (ext == "tsv") {
    |        ^^ +1  else if
    | …
  7 | } else if (ext == "rds") {
    |        ^^ +1  else if
    | …
  9 | } else {
    |   ^^^^ +1  else
```

knalr and jarl both score `read_table()` **4**. Putting the last
`if` inside a separate `else { ... }` would raise knalr's score
**from 4 to 6**. jarl's score would stay at **4**.

## `switch()`

Every check above compares the same value. With `switch()`, the
extension appears just once, next to the list of readers.

```r
read_table <- function(path) {
  switch(tolower(tools::file_ext(path)),
    csv = read.csv(path),
    tsv = read.delim(path),
    rds = readRDS(path),
    stop("Unknown file type")
  )
}
```

```text
import.R:1:15  read_table
  Cognitive complexity 1  (8 lines, depth 1)
  2 | switch(tolower(tools::file_ext(path)),
    | ^^^^^^ +1  switch
```

knalr's score drops **from 4 to 1** because there's one choice to
follow. jarl counts each alternative, including the fallback, so
both versions score **4**.

An `if` inside a branch adds 2 points in knalr. An `if` in the
expression that selects the file type adds 1.

## Logical operators

### Short-circuit operators `&&` and `||`

A series of `&&` checks reads as a list of requirements. Switching
to `||` introduces alternatives. knalr counts each run of the same
operator once. Parentheses alone don't start a new run.

```r
can_edit <- function(owner, admin, active, locked) {
  if (active && owner && !locked) return(TRUE)
  if (active && admin && !locked) return(TRUE)
  FALSE
}
```

```text
edit.R:1:13  can_edit
  Cognitive complexity 4  (5 lines, depth 1)
  2 | if (active && owner && !locked) return(TRUE)
    | ^^ +1  if
    |            ^^ +1  &&
  3 | if (active && admin && !locked) return(TRUE)
    | ^^ +1  if
    |            ^^ +1  &&
```

Both lines require an active account and an unlocked document.
Grouping the two roles lets those requirements appear just once.

```r
can_edit <- function(owner, admin, active, locked) {
  active && !locked && (owner || admin)
}
```

```text
edit.R:1:13  can_edit
  Cognitive complexity 2  (3 lines, depth 0)
  2 | active && !locked && (owner || admin)
    |        ^^ +1  &&
    |                             ^^ +1  ||
```

Grouping the roles brings knalr's score **from 4 to 2**. jarl counts
each operator separately and its score drops **from 9 to 4**.

The rewrite assumes single `TRUE` or `FALSE` values. An `if`
condition of `NA` raises an error, while a logical expression
can return `NA`.

### Vectorised conditions with `&` and `|`

Seniors and students qualify for a discount at different income
levels. The grouping determines which income limit applies.

```r
eligible <- function(age, income, student) {
  (age >= 65 & income < 30000) | (student & income < 15000)
}
```

```text
eligibility.R:1:13  eligible
  Cognitive complexity 3  (3 lines, depth 0)
  2 | (age >= 65 & income < 30000) | (student & income < 15000)
    |            ^ +1  &
    |                              ^ +1  |
    |                                         ^ +1  &
```

Naming the two groups makes each rule readable on its own.

```r
eligible <- function(age, income, student) {
  eligible_senior <- age >= 65 & income < 30000
  eligible_student <- student & income < 15000
  eligible_senior | eligible_student
}
```

```text
eligibility.R:1:13  eligible
  Cognitive complexity 0  (5 lines, depth 0)
```

knalr's score drops **from 3 to 0** because no single expression
mixes `&` and `|` anymore. jarl scores both versions **0**.

### Row filters in dplyr and data.table

A comma between conditions in `dplyr::filter()` means “and”.
The report marks it as `implicit &`.

```r
paid_orders <- function(orders) {
  dplyr::filter(orders, paid, shipped | collected)
}
```

```text
orders.R:1:16  paid_orders
  Cognitive complexity 2  (3 lines, depth 0)
  2 | dplyr::filter(orders, paid, shipped | collected)
    |                           ^ +1  implicit &
    |                                     ^ +1  |
```

The same filter in data.table uses an explicit `&`. Counting the
selected orders by store adds nothing. Joins, `by`, `:=` and `.SD`
have no cost of their own.

```r
by_store <- function(orders) {
  orders[paid & (shipped | collected), .N, by = store]
}
```

```text
orders.R:1:13  by_store
  Cognitive complexity 2  (3 lines, depth 0)
  2 | orders[paid & (shipped | collected), .N, by = store]
    |             ^ +1  &
    |                        ^ +1  |
```

knalr scores both filters **2** and jarl scores both **0**. The
parentheses in data.table make `paid` apply to both groups. Without
them, an unpaid order would pass if it had been collected.

### `when_all()`, `when_any()` and `filter_out()`

In dplyr 1.2 and later, `when_all()` and `when_any()` can spell out
“and” and “or”. The first filter keeps paid orders that have shipped
or been collected. The second drops cancelled orders that are unpaid
or refunded.

```r
library(dplyr)

filter(orders, when_all(paid, when_any(shipped, collected)))
filter_out(orders, cancelled, when_any(unpaid, refunded))
```

```text
orders.R:1:1  <script>
  Cognitive complexity 4  (4 lines, depth 0)
  3 | filter(orders, when_all(paid, when_any(shipped, collected)))
    |                             ^ +1  implicit &
    |                                               ^ +1  implicit |
  4 | filter_out(orders, cancelled, when_any(unpaid, refunded))
    |                             ^ +1  implicit &
    |                                              ^ +1  implicit |
```

knalr groups code outside functions under `<script>`. The two
filters add 2 points each, giving the script **4** in knalr and
**0** in jarl. The default limit in knalr is 15 for both functions
and scripts.

## Vectorised choices

### `ifelse()`, `if_else()` and `fifelse()`

An order past its due date is “Overdue” if it's still in transit
and “Late” if it has arrived. Here `due` and `delivered` are dates.
A missing delivery date means the order hasn't arrived.

```r
library(dplyr)

delivery_status <- function(orders, today = Sys.Date()) {
  mutate(orders,
    days_late = if_else(
      cancelled, NA_integer_,
      pmax(as.integer(if_else(is.na(delivered), today, delivered) - due), 0L)
    ),
    status = if_else(
      cancelled, "Cancelled",
      if_else(
        is.na(due), "No due date",
        if_else(
          is.na(delivered),
          if_else(days_late > 0, "Overdue", "In transit"),
          if_else(days_late > 0, "Late", "On time")
        )
      )
    )
  )
}
```

```text
delivery.R:3:20  delivery_status
  Cognitive complexity 17 exceeds the limit of 15  (19 lines, depth 4)
   5 | days_late = if_else(
     |             ^^^^^^^ +1  if_else
     | …
   7 |   pmax(as.integer(if_else(is.na(delivered), today, delivered) - due), 0L)
     |                   ^^^^^^^ +2  if_else inside if_else at 5:17
     | …
   9 | status = if_else(
     |          ^^^^^^^ +1  if_else
     | …
  11 |   if_else(
     |   ^^^^^^^ +2  if_else inside if_else at 9:14
     | …
  13 |     if_else(
     |     ^^^^^^^ +3  if_else inside if_else at 11:7
     | …
  15 |       if_else(days_late > 0, "Overdue", "In transit"),
     |       ^^^^^^^ +4  if_else inside if_else at 13:9
  16 |       if_else(days_late > 0, "Late", "On time")
     |       ^^^^^^^ +4  if_else inside if_else at 13:9
  Tip  Try a flat case_when() or a lookup table. Check missing values and result types.
```

knalr flags `delivery_status()` at **17**. The two checks on
`days_late` cost 4 points each because they're three levels deep.
jarl scores the function **0**. knalr treats nested `ifelse()` and
`data.table::fifelse()` calls the same way as `dplyr::if_else()`.

knalr matches named arguments first. A choice inside `missing` or
`na` counts as a nested result. Options like `ptype` and `size` stay
at the surrounding depth.

### `case_when()`

`coalesce()` uses today's date for orders still in transit.
`case_when()` lists the possible outcomes in order. The first
rule preserves the missing result when `cancelled` is unknown.

```r
library(dplyr)

delivery_status <- function(orders, today = Sys.Date()) {
  mutate(orders,
    days_late = if_else(
      cancelled, NA_integer_,
      pmax(as.integer(coalesce(delivered, today) - due), 0L)
    ),
    status = case_when(
      is.na(cancelled) ~ NA_character_,
      cancelled ~ "Cancelled",
      is.na(due) ~ "No due date",
      is.na(delivered) & days_late > 0 ~ "Overdue",
      is.na(delivered) ~ "In transit",
      days_late > 0 ~ "Late",
      .default = "On time"
    )
  )
}
```

```text
delivery.R:3:20  delivery_status
  Cognitive complexity 1  (17 lines, depth 1)
  5 | days_late = if_else(
    |             ^^^^^^^ +1  if_else
```

knalr's score drops **from 17 to 1**. The only remaining point is
the check that leaves `days_late` blank for cancelled orders.
jarl scores both versions **0**.

The order of the rules matters. An overdue order also matches
`is.na(delivered)`, so “Overdue” has to come before “In transit”.

### Nested `case_when()` calls

Here a second decision sets the discount for members.

```r
discount <- function(member, total) {
  dplyr::case_when(
    member ~ dplyr::case_when(total >= 100 ~ 0.15, .default = 0.10),
    .default = 0
  )
}
```

```text
discounts.R:1:13  discount
  Cognitive complexity 2  (6 lines, depth 2)
  3 | member ~ dplyr::case_when(total >= 100 ~ 0.15, .default = 0.10),
    |                 ^^^^^^^^^ +2  case_when inside case_when at 2:10
```

Putting the higher discount first brings both membership rules
into one list.

```r
discount <- function(member, total) {
  dplyr::case_when(
    member & total >= 100 ~ 0.15,
    member ~ 0.10,
    .default = 0
  )
}
```

```text
discounts.R:1:13  discount
  Cognitive complexity 0  (7 lines, depth 0)
```

knalr's score drops **from 2 to 0**. jarl scores both versions **0**.
Order still matters. Reversing the rows would give every member 10%
without changing either score.

### `fcase()` and `replace_when()`

In a data.table update, `:=` adds nothing. The two nested `fifelse()`
calls give the script **3** in knalr. jarl scores it **0**.

```r
orders[, status := data.table::fifelse(
  is.na(days), "Pending",
  data.table::fifelse(days > 0, "Late", "On time")
)]
```

```text
orders.R:1:1  <script>
  Cognitive complexity 3  (4 lines, depth 2)
  1 | orders[, status := data.table::fifelse(
    |                                ^^^^^^^ +1  fifelse
    | …
  3 |   data.table::fifelse(days > 0, "Late", "On time")
    |               ^^^^^^^ +2  fifelse inside fifelse at 1:32
```

A flat `fcase()` pairs each condition with a result.
`replace_when()` changes only matching values. knalr and jarl
both score `set_fees()` **0**.

```r
set_fees <- function(orders) {
  orders[, fee := data.table::fcase(pickup, 0, total >= 50, 2.50, default = 4.95)]
  orders[, fee := dplyr::replace_when(fee, cancelled ~ 0)]
}
```

```text
fees.R:1:13  set_fees
  Cognitive complexity 0  (4 lines, depth 0)
```

In all three case functions, a decision inside a result or the
default sits one level deeper. Here the nested `if_else()` gives
`net_sales()` **2** in knalr and **0** in jarl.

```r
net_sales <- function(paid, refunded, amount) {
  dplyr::case_when(
    paid ~ dplyr::if_else(refunded, 0, amount),
    .default = 0
  )
}
```

```text
sales.R:1:14  net_sales
  Cognitive complexity 2  (6 lines, depth 2)
  3 | paid ~ dplyr::if_else(refunded, 0, amount),
    |               ^^^^^^^ +2  if_else inside case_when at 2:10
```

## Pipes and data transformations

**Pipe length has no cost.** Each `|>` or `%>%` adds zero points
and leaves control flow depth unchanged. knalr scores the decisions
inside each step using the same rules as for direct calls.

```r
library(dplyr)

sales_by_store <- function(orders) {
  orders |>
    filter(paid) |>
    mutate(amount = price * quantity) |>
    group_by(store) |>
    summarise(sales = sum(amount)) |>
    arrange(desc(sales))
}
```

```text
sales.R:3:19  sales_by_store
  Cognitive complexity 0  (8 lines, depth 0)
```

All five steps together score **0**. Changing `filter(paid)` to
`filter(paid, shipped | collected)` would give **2** for the
[mixed filter conditions](#row-filters-in-dplyr-and-datatable).
Splitting the five steps into five assignments would leave those
points unchanged.

For calls it recognises, knalr matches named arguments and follows
the piped value into the call. For example, `x |> ifelse(yes, no)`
and `ifelse(x, yes, no)` both score **1** for the choice. A direct
`_` placeholder in `|>` or `.` in `%>%` can put the value in a
different argument.

### Successive and nested joins

Use `knalr check --explain` to see how tables come together. The
**Data transformations** line reports how many extra tables you
prepare for joins and binds (**branches**) and how deeply those
preparations nest (**depth**). These numbers have no effect on
cognitive complexity or CI. The text report omits this line when
there are no branches.

Here the first join looks up active customers. The second looks up
store locations.

```r
library(dplyr)

label_orders <- function(orders, customers, stores) {
  orders |>
    left_join(customers |> filter(active), by = "customer_id") |>
    left_join(stores |> select(store_id, city), by = "store_id")
}
```

```text
stores.R:3:17  label_orders
  Cognitive complexity 0  (5 lines, depth 0)
  Data transformations  2 branches, depth 1
```

Each join prepares its second table (the `y` argument), so there
are **2 branches**.
Both attach directly to the orders table, giving **depth 1**.
A join against an existing table, such as `left_join(orders, customers)`,
adds no branch. Writing `left_join(orders, filter(customers, active))`
counts the same branch as the first join above.

Now we want each customer's country. We need to join regions to
customers before we can join customers to orders.

```r
library(dplyr)

label_orders <- function(orders, customers, regions) {
  orders |>
    left_join(
      customers |>
        filter(active) |>
        left_join(regions |> select(region_id, country), by = "region_id"),
      by = "customer_id"
    )
}
```

```text
regions.R:3:17  label_orders
  Cognitive complexity 0  (9 lines, depth 0)
  Data transformations  2 branches, depth 2
```

There are still **2 branches**. The regions lookup sits inside the
customers lookup, so the depth rises to **2**. All three functions
above score **0** in both knalr and jarl.

### Combining results

For `bind_rows()` and `bind_cols()`, knalr counts the prepared
inputs. One prepared input adds no branches, two add one and three
add two. Here two channel counts and an overall count give **2 branches**.

```r
library(dplyr)

sales_counts <- function(sales) {
  bind_rows(
    online = sales |> filter(channel == "online") |> count(store),
    shop = sales |> filter(channel == "shop") |> count(store),
    total = sales |> count(store),
    .id = "channel"
  )
}
```

```text
counts.R:3:17  sales_counts
  Cognitive complexity 0  (8 lines, depth 0)
  Data transformations  2 branches, depth 1
```

The three counts are independent, so depth is **1**. If the inputs
already contain branches, knalr treats the deepest input as the
main table. Reordering the inputs preserves both measurements.

### What knalr can follow

- knalr recognises dplyr's `left_join()`, `right_join()`, `inner_join()`,
  `full_join()`, `semi_join()`, `anti_join()`, `nest_join()`, `cross_join()`
  and the two binds above. The names can be bare or prefixed with `dplyr::`.
- A prepared table is the result of one of those calls or a recognised
  transformation such as `filter()`, `select()`, `mutate()`, `group_by()`,
  `summarise()` or `count()`. Cleaning a column inside `mutate()`, as in
  `email = email |> trimws() |> tolower()`, adds no table branch.
- If `current <- filter(customers, active)` immediately precedes
  `left_join(orders, current)`, knalr counts the same branch as the
  inline version, provided the name appears only once more in that
  block. It follows simple `<-` and `=` assignments within a single
  scoring region.
- knalr reads the source without running R. It cannot infer what a
  custom helper returns, resolve aliases reliably or trace a table
  through arbitrary assignments. A zero branch count can also mean
  that knalr couldn't follow the inputs.

## Callbacks

A callback is a function passed to another function. Here `sites`
is a list of data frames, one per site. The callback estimates the
daily change in score for each site with at least three complete
observations spanning two or more days.

```r
site_slopes <- function(sites) {
  lapply(sites, \(x) {
    rows <- x[complete.cases(x$day, x$score), ]
    if (nrow(rows) < 3) return(NA_real_)
    if (length(unique(rows$day)) < 2) return(NA_real_)
    unname(coef(lm(score ~ day, data = rows))["day"])
  })
}
```

```text
slopes.R:1:16  site_slopes
  Cognitive complexity 0  (8 lines, depth 0)
slopes.R:2:17  lapply callback in site_slopes (line 1)
  Cognitive complexity 2  (6 lines, depth 1)
  4 | if (nrow(rows) < 3) return(NA_real_)
    | ^^ +1  if
  5 | if (length(unique(rows$day)) < 2) return(NA_real_)
    | ^^ +1  if
```

### Formula callbacks in purrr

The same calculation can be written as a formula in `purrr::map()`.
Each early return still skips just one site.

```r
site_slopes <- function(sites) {
  purrr::map(sites, ~ {
    rows <- .x[complete.cases(.x$day, .x$score), ]
    if (nrow(rows) < 3) return(NA_real_)
    if (length(unique(rows$day)) < 2) return(NA_real_)
    unname(coef(lm(score ~ day, data = rows))["day"])
  })
}
```

```text
slopes.R:1:16  site_slopes
  Cognitive complexity 0  (8 lines, depth 0)
slopes.R:2:21  purrr::map callback in site_slopes (line 1)
  Cognitive complexity 2  (6 lines, depth 1)
  4 | if (nrow(rows) < 3) return(NA_real_)
    | ^^ +1  if
  5 | if (length(unique(rows$day)) < 2) return(NA_real_)
    | ^^ +1  if
```

knalr scores `site_slopes()` **0** and the callback **2** in both
versions. In jarl, switching to the formula takes `site_slopes()`
**from 0 to 5** and the callback **from 5 to 0**. The points move
to the outer function even though the same checks run per site.

This applies to purrr's map and walk functions, including `map_if()`
and `map_at()`, as well as `modify()`, `modify_if()`, `modify_at()`,
`reduce()`, `accumulate()`, `keep()`, `discard()`, `detect()`, `some()`
and `every()`. knalr also recognises `safely()`,
`possibly()`, `quietly()`, `as_mapper()` and
[`rlang::as_function()`](https://rlang.r-lib.org/reference/as_function.html).

### Formula callbacks in dplyr

The check in `across()` returns `NA` for an all-missing column,
where `mean()` would return `NaN`.

```r
summarise_scores <- function(df) {
  dplyr::summarise(df,
    dplyr::across(starts_with("score_"),
      ~ if (all(is.na(.x))) NA_real_ else mean(.x, na.rm = TRUE)
    )
  )
}
```

```text
scores.R:1:21  summarise_scores
  Cognitive complexity 0  (7 lines, depth 0)
scores.R:4:7  dplyr::across callback in summarise_scores (line 1)
  Cognitive complexity 2  (1 line, depth 1)
  4 | ~ if (all(is.na(.x))) NA_real_ else mean(.x, na.rm = TRUE)
    |   ^^ +1  if
    |                                ^^^^ +1  else
```

knalr scores `summarise_scores()` **0** and the callback **2**,
regardless of how many columns match. jarl scores the outer function
**2** and the callback **0**.

The same rule applies to `if_any()` and `if_all()`, including a direct
`list()` of functions in `.fns`. knalr also scores
callbacks in [`group_map()`, `group_modify()` and `group_walk()`](https://dplyr.tidyverse.org/reference/group_map.html)
separately. Column selectors stay in the surrounding function.

## Shiny

knalr scores each output, reactive expression and observer separately.
jarl counts their checks towards `server()`, so even simple outputs
can add up to a high score.

### Render functions

Two outputs use the same filtered sales data. One counts orders.
The other shows a total or an average per order, with or without
tax. An empty selection and a selection with missing prices get
different messages.

```r
server <- function(input, output, session) {
  output$count <- renderText({
    n <- nrow(filtered_sales())
    if (n == 1) "1 order" else paste(n, "orders")
  })

  output$amount <- renderText({
    x <- filtered_sales()
    if (nrow(x) > 0) {
      amount <- if (input$include_tax) x$gross else x$net
      if (any(!is.na(amount))) {
        if (input$per_order) {
          sprintf("%.2f per order", mean(amount, na.rm = TRUE))
        } else {
          sprintf("%.2f total", sum(amount, na.rm = TRUE))
        }
      } else {
        "No prices"
      }
    } else {
      "No orders"
    }
  })
}
```

```text
app.R:1:11  server
  Cognitive complexity 0  (24 lines, depth 0)
app.R:2:19  output$count <renderText> in server (line 1)
  Cognitive complexity 2  (4 lines, depth 1)
  4 | if (n == 1) "1 order" else paste(n, "orders")
    | ^^ +1  if
    |                       ^^^^ +1  else

app.R:7:20  output$amount <renderText> in server (line 1)
  Cognitive complexity 12  (17 lines, depth 3)
   9 | if (nrow(x) > 0) {
     | ^^ +1  if
  10 |   amount <- if (input$include_tax) x$gross else x$net
     |             ^^ +2  if inside if at 9:5
     |                                            ^^^^ +1  else inside if at 9:5
  11 |   if (any(!is.na(amount))) {
     |   ^^ +2  if inside if at 9:5
  12 |     if (input$per_order) {
     |     ^^ +3  if inside if at 11:7
     | …
  14 |     } else {
     |       ^^^^ +1  else inside if at 11:7
     | …
  17 |   } else {
     |     ^^^^ +1  else inside if at 9:5
     | …
  20 | } else {
     |   ^^^^ +1  else
```

knalr scores `output$count` **2**, `output$amount` **12** and
`server()` **0**. jarl gives `server()` a single score of **6**.
The report points to the `per_order` check, three levels deep
inside `output$amount`.

Handling “No orders” and “No prices” first leaves the choice
between a mean and a sum at the top level.

```r
server <- function(input, output, session) {
  output$count <- renderText({
    n <- nrow(filtered_sales())
    if (n == 1) "1 order" else paste(n, "orders")
  })

  output$amount <- renderText({
    x <- filtered_sales()
    if (nrow(x) == 0) return("No orders")

    amount <- if (input$include_tax) x$gross else x$net
    amount <- amount[!is.na(amount)]
    if (length(amount) == 0) return("No prices")

    if (input$per_order) {
      sprintf("%.2f per order", mean(amount))
    } else {
      sprintf("%.2f total", sum(amount))
    }
  })
}
```

```text
app.R:1:11  server
  Cognitive complexity 0  (21 lines, depth 0)
app.R:2:19  output$count <renderText> in server (line 1)
  Cognitive complexity 2  (4 lines, depth 1)
  4 | if (n == 1) "1 order" else paste(n, "orders")
    | ^^ +1  if
    |                       ^^^^ +1  else

app.R:7:20  output$amount <renderText> in server (line 1)
  Cognitive complexity 6  (14 lines, depth 1)
   9 | if (nrow(x) == 0) return("No orders")
     | ^^ +1  if
     | …
  11 | amount <- if (input$include_tax) x$gross else x$net
     |           ^^ +1  if
     |                                          ^^^^ +1  else
     | …
  13 | if (length(amount) == 0) return("No prices")
     | ^^ +1  if
     | …
  15 | if (input$per_order) {
     | ^^ +1  if
     | …
  17 | } else {
     |   ^^^^ +1  else
```

knalr's score for `output$amount` drops **from 12 to 6**.
`output$count` stays at **2** and `server()` at **0**. In jarl,
the two early returns raise the score for `server()` **from 6 to 8**.

### Reactive expressions and observers

Here the first check selects the rows to display. The second runs
when someone clicks Save.

```r
server <- function(input, output, session) {
  selected <- reactive({
    if (is.null(input$store)) return(sales)
    subset(sales, store == input$store)
  })
  observeEvent(input$save, {
    if (nrow(selected()) == 0) return()
    save_sales(selected())
  })
}
```

```text
app.R:1:11  server
  Cognitive complexity 0  (10 lines, depth 0)
app.R:2:15  <reactive> in server (line 1)
  Cognitive complexity 1  (4 lines, depth 1)
  3 | if (is.null(input$store)) return(sales)
    | ^^ +1  if

app.R:6:3  <observeEvent> in server (line 1)
  Cognitive complexity 1  (4 lines, depth 1)
  7 | if (nrow(selected()) == 0) return()
    | ^^ +1  if
```

knalr scores `server()` **0** and gives `reactive()` and
`observeEvent()` **1** each. jarl scores `server()` **5**.

A check in the event expression itself, such as a condition on
`input$save`, still belongs to `server()`. The scores don't measure
how reactive expressions interact.

### Supported Shiny functions and widgets

knalr also recognises `observe()`, `eventReactive()`, `renderPlot()`,
`renderCachedPlot()`, `renderUI()`, `renderPrint()`, `renderImage()`,
`renderTable()` and `renderDataTable()`. Widget support includes
DT's `renderDT()` and `renderDataTable()`, `plotly::renderPlotly()`
and `leaflet::renderLeaflet()`.

The report keeps the output name when you pass a renderer through
[`bindCache()` or `bindEvent()`](https://shiny.posit.co/r/reference/shiny/latest/bindevent.html).

## Errors and warnings

### `tryCatch()`

Even if the file exists, `readRDS()` can fail. The report separates
the decision to handle a read error from the check for `strict`
inside the handler.

```r
read_cache <- function(path, strict = FALSE) {
  if (!file.exists(path)) return(NULL)
  tryCatch(
    readRDS(path),
    error = function(e) {
      if (strict) stop(e)
      NULL
    }
  )
}
```

```text
cache.R:1:15  read_cache
  Cognitive complexity 2  (10 lines, depth 1)
  2 | if (!file.exists(path)) return(NULL)
    | ^^ +1  if
    | …
  5 |   error = function(e) {
    |   ^^^^^ +1  handler

cache.R:5:13  error in read_cache (line 1)
  Cognitive complexity 1  (4 lines, depth 1)
  6 | if (strict) stop(e)
    | ^^ +1  if
```

knalr scores `read_cache()` **2** and the handler **1**. jarl scores
`read_cache()` **3** and the handler **2**.

In knalr, each named handler adds 1 plus its nesting depth. Cleanup
in `finally` runs either way and adds nothing on its own.

### `try_fetch()` and `withCallingHandlers()`

This handler supplies a fallback date when parsing fails.

```r
parse_date <- function(x) {
  rlang::try_fetch(as.Date(x), error = function(e) as.Date(NA))
}
```

```text
dates.R:1:15  parse_date
  Cognitive complexity 1  (3 lines, depth 1)
  2 | rlang::try_fetch(as.Date(x), error = function(e) as.Date(NA))
    |                              ^^^^^ +1  handler

dates.R:2:40  error in parse_date (line 1)
  Cognitive complexity 0  (1 line, depth 0)
```

The warning handler logs the message and lets the calculation
continue. The report labels it `calling handler`.

```r
fit_model <- function(data, log_path) {
  withCallingHandlers(
    lm(price ~ area, data = data),
    warning = function(w) write(conditionMessage(w), log_path, append = TRUE)
  )
}
```

```text
model.R:1:14  fit_model
  Cognitive complexity 1  (6 lines, depth 1)
  4 | warning = function(w) write(conditionMessage(w), log_path, append = TRUE)
    | ^^^^^^^ +1  calling handler

model.R:4:15  warning in fit_model (line 1)
  Cognitive complexity 0  (1 line, depth 0)
```

knalr gives each outer function **1** for handling an error or
warning, even without an explicit `if`. Each handler scores **0**.
jarl scores all four functions **0**.

## Direct recursion

Each call moves up one category until the parent ID is `NA`.

```r
root_category <- function(id, parents) {
  parent <- parents[[id]]
  if (is.na(parent)) return(id)
  root_category(parent, parents)
}
```

```text
categories.R:1:18  root_category
  Cognitive complexity 2  (5 lines, depth 1)
  3 | if (is.na(parent)) return(id)
    | ^^ +1  if
  4 | root_category(parent, parents)
    | ^^^^^^^^^^^^^ +1  recursion
```

knalr scores `root_category()` **2**, one point for the stopping
condition and one for recursion. jarl scores it **3**. knalr counts
recursion once, even if the function calls itself in several places.
It doesn't trace cycles through other functions.

## testthat

### `test_that()`

This test calls [`read_orders()`](#nested-conditions-and-early-returns)
on two files. In `mixed.csv`, orders 101 and 103 are paid and order
102 is unpaid. In `unpaid.csv`, no orders are paid.

```r
test_that("paid_only filters the example files", {
  for (path in c("mixed.csv", "unpaid.csv")) {
    orders <- read_orders(path, paid_only = TRUE)
    if (!is.null(orders)) {
      if (nrow(orders) > 0) {
        expect_true(all(orders$paid))
      }
    }
  }
})
```

```text
test-orders.R:1:1  test_that("paid_only filters the example files")
  Cognitive complexity 6  (10 lines, depth 3)
  2 | for (path in c("mixed.csv", "unpaid.csv")) {
    | ^^^ +1  for
    | …
  4 |   if (!is.null(orders)) {
    |   ^^ +2  if inside for at 2:3
  5 |     if (nrow(orders) > 0) {
    |     ^^ +3  if inside if at 4:5
```

The test checks that every returned order is paid. It would still
pass if the reader returned only order 101. The second file normally
produces zero rows, so the test skips its only expectation.

With one test per file, the expected result is explicit in each case.

```r
test_that("paid_only keeps both paid orders", {
  orders <- read_orders("mixed.csv", paid_only = TRUE)
  expect_equal(orders$id, c(101, 103))
  expect_true(all(orders$paid))
})

test_that("a file of unpaid orders gives zero rows", {
  orders <- read_orders("unpaid.csv", paid_only = TRUE)
  expect_equal(nrow(orders), 0L)
})
```

```text
test-orders.R:1:1  test_that("paid_only keeps both paid orders")
  Cognitive complexity 0  (5 lines, depth 0)
test-orders.R:7:1  test_that("a file of unpaid orders gives zero rows")
  Cognitive complexity 0  (4 lines, depth 0)
```

knalr scores the original test **6** and each new test **0**.
jarl scores the original and both new tests **0** because the loop
and checks sit outside any function.

knalr highlights the nested checks. The expectation about order IDs
is what catches the missing order.

### `describe()` and `it()`

knalr scores the `describe()` group **0**
and the `it()` test **1**. jarl scores both blocks **0**.

```r
describe("import", {
  it("accepts each supported format", {
    for (path in examples) expect_s3_class(read_table(path), "data.frame")
  })
})
```

```text
test-import.R:1:1  describe("import")
  Cognitive complexity 0  (5 lines, depth 0)
test-import.R:2:3  it("accepts each supported format") in describe("import") (line 1)
  Cognitive complexity 1  (3 lines, depth 1)
  3 | for (path in examples) expect_s3_class(read_table(path), "data.frame")
    | ^^^ +1  for
```

knalr recognises a literal description or a body in braces. Code that
builds the description still counts towards the surrounding group.

## Model formulas and survey designs

In a mixed model, `||` specifies
[uncorrelated random effects](https://lme4.github.io/lme4/reference/lmer.html).
Counting it as a logical “or” would inflate the score.

```r
fit <- lme4::lmer(Reaction ~ Days + (Days || Subject), data = sleepstudy)
means <- survey::svyby(~income, ~region, design, survey::svymean)
model <- survey::svyglm(income ~ age * education, design = design,
  subset = eligible & (working | retired)
)
```

```text
survey.R:1:1  <script>
  Cognitive complexity 2  (5 lines, depth 0)
  4 | subset = eligible & (working | retired)
    |                   ^ +1  &
    |                              ^ +1  |
```

knalr scores this script **2** for the
filter in `subset`. That's down from **3** in knalr 0.4.0, which
also counted `||`. jarl scores the script **0**.

The formulas in [`svyby()`](https://rdrr.io/cran/survey/man/svyby.html)
select variables, and `age * education` specifies an
[interaction](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/formula.html).

## ggplot2

A ggplot2 formula can be a function. Here one selects the last row
for a label and another displays zero as “Free”.

```r
ggplot(sales, aes(month, amount)) +
  geom_line() +
  geom_text(data = ~ tail(.x, 1), aes(label = amount)) +
  scale_y_continuous(
    labels = ~ ifelse(.x == 0, "Free", paste0("$", .x))
  )
```

```text
sales.R:3:20  data
  Cognitive complexity 0  (1 line, depth 0)
sales.R:5:14  labels
  Cognitive complexity 1  (1 line, depth 1)
  5 | labels = ~ ifelse(.x == 0, "Free", paste0("$", .x))
    |            ^^^^^^ +1  ifelse
```

knalr scores `data` **0** and `labels`
**1** for the `ifelse()`. jarl scores both callbacks **0**. Layers
and mappings in `aes()` add nothing.

knalr recognises the named `data` argument in
[`geom_*()` and `stat_*()`](https://ggplot2.tidyverse.org/reference/geom_point.html)
and in `ggplot2::layer()`. For
[`scale_*()`](https://ggplot2.tidyverse.org/reference/scale_continuous.html),
the named callback arguments are `labels`, `breaks`, `minor_breaks`
and `limits`.

## Default arguments and nested functions

The outer function sets the currency symbol. The function it returns
chooses how many decimal places to show when `digits` is omitted.

```r
price_formatter <- function(symbol) {
  function(x, digits = if (is.integer(x)) 0 else 2) {
    paste0(symbol, formatC(x, format = "f", digits = digits))
  }
}
```

```text
prices.R:1:20  price_formatter
  Cognitive complexity 0  (5 lines, depth 0)
prices.R:2:3  <anonymous> in price_formatter (line 1)
  Cognitive complexity 2  (3 lines, depth 1)
  2 | function(x, digits = if (is.integer(x)) 0 else 2) {
    |                      ^^ +1  if
    |                                           ^^^^ +1  else
```

knalr scores `price_formatter()` **0** and the inner function **2**
for the choice in `digits`. jarl scores both functions **0**.
A nested function starts at zero in knalr, even inside a loop or
as a default argument.

## S3, S4, S7 and R6 methods

Both tools score the functions that implement methods. knalr also
shows which method or validator a check belongs to and how much
nesting contributes to its score.

### S3

The `print()` method for an invoice shows the outstanding balance
and, if available, the due date. A paid invoice needs neither.

```r
print.invoice <- function(x, ...) {
  balance <- x$total - x$amount_paid
  cat("Invoice", x$id, "\n")
  if (balance > 0) {
    cat("Amount due:", balance, "\n")
    if (!is.na(x$due)) {
      if (x$due < Sys.Date()) {
        cat("Overdue since", format(x$due), "\n")
      } else {
        cat("Due on", format(x$due), "\n")
      }
    }
  } else {
    cat("Paid\n")
  }
  invisible(x)
}
```

```text
invoice.R:1:18  print.invoice
  Cognitive complexity 8  (17 lines, depth 3)
   4 | if (balance > 0) {
     | ^^ +1  if
     | …
   6 |   if (!is.na(x$due)) {
     |   ^^ +2  if inside if at 4:3
   7 |     if (x$due < Sys.Date()) {
     |     ^^ +3  if inside if at 6:5
     | …
   9 |     } else {
     |       ^^^^ +1  else inside if at 6:5
     | …
  13 | } else {
     |   ^^^^ +1  else
```

The date comparison only matters for an unpaid invoice with a known
due date. Returning early for the other two cases makes that clear.
Each return still gives back the invoice invisibly, as a `print()`
method usually does.

```r
print.invoice <- function(x, ...) {
  balance <- x$total - x$amount_paid
  cat("Invoice", x$id, "\n")
  if (balance <= 0) {
    cat("Paid\n")
    return(invisible(x))
  }

  cat("Amount due:", balance, "\n")
  if (is.na(x$due)) return(invisible(x))

  label <- if (x$due < Sys.Date()) "Overdue since" else "Due on"
  cat(label, format(x$due), "\n")
  invisible(x)
}
```

```text
invoice.R:1:18  print.invoice
  Cognitive complexity 4  (15 lines, depth 1)
   4 | if (balance <= 0) {
     | ^^ +1  if
     | …
  10 | if (is.na(x$due)) return(invisible(x))
     | ^^ +1  if
     | …
  12 | label <- if (x$due < Sys.Date()) "Overdue since" else "Due on"
     |          ^^ +1  if
     |                                                  ^^^^ +1  else
```

knalr's score drops **from 8 to 4**. All three checks now sit at the
same level. The two early returns take jarl's score **from 4 to 6**.

knalr also recognises methods registered with `registerS3method()`.

### S4

A survey summary groups ratings into three categories. The report
names both the generic (`summary`) and the class (`Survey`).

```r
setClass("Survey", slots = c(score = "numeric"))

setMethod("summary", "Survey", function(object, ...) {
  score <- object@score
  status <- ifelse(
    is.na(score), "Missing",
    ifelse(score >= 7, "Satisfied", "Other")
  )
  table(status)
})
```

```text
survey.R:3:32  setMethod("summary", "Survey")
  Cognitive complexity 3  (8 lines, depth 2)
  5 | status <- ifelse(
    |           ^^^^^^ +1  ifelse
    | …
  7 |   ifelse(score >= 7, "Satisfied", "Other")
    |   ^^^^^^ +2  ifelse inside ifelse at 5:13
```

Replacing the nested `ifelse()` calls with a
[flat `case_when()`](#case_when) would bring knalr's score
**from 3 to 0**. jarl scores both versions **0**.

### S7

The validator checks that the dates form a valid range. The
`format()` method returns a single date when the two dates match.

```r
DateRange <- S7::new_class(
  "DateRange",
  properties = list(start = S7::class_Date, end = S7::class_Date),
  validator = function(self) {
    if (length(self@start) != 1L || length(self@end) != 1L) {
      return("Supply one start date and one end date")
    }
    if (is.na(self@start) || is.na(self@end)) return("Missing date")
    if (self@start > self@end) "Start cannot be after end"
  }
)

S7::method(format, DateRange) <- function(x, ...) {
  if (x@start == x@end) return(format(x@start))
  paste(format(x@start), "to", format(x@end))
}
```

```text
dates.R:4:15  "DateRange" validator
  Cognitive complexity 5  (7 lines, depth 1)
  5 | if (length(self@start) != 1L || length(self@end) != 1L) {
    | ^^ +1  if
    |                              ^^ +1  ||
    | …
  8 | if (is.na(self@start) || is.na(self@end)) return("Missing date")
    | ^^ +1  if
    |                       ^^ +1  ||
  9 | if (self@start > self@end) "Start cannot be after end"
    | ^^ +1  if

dates.R:13:34  S7::method(format, DateRange)
  Cognitive complexity 1  (4 lines, depth 1)
  14 | if (x@start == x@end) return(format(x@start))
     | ^^ +1  if
```

knalr scores the validator **5** and `format()` **1**. The early
returns keep the checks at the same depth. jarl counts the returns
as extra paths and scores the validator **8** and `format()` **3**.

knalr also recognises S7 constructors and
[methods that take two classes](../tests/fixtures/methods.R).

### R6

The cart checks prices in `add()` and applies a shipping fee in
`total()`. Each method has its own score in both tools.

```r
Cart <- R6::R6Class("Cart", public = list(
  prices = numeric(),
  add = function(price) {
    if (!is.finite(price) || price < 0) stop("Invalid price")
    self$prices <- c(self$prices, price)
  },
  total = function() {
    amount <- sum(self$prices)
    if (amount > 0 && amount < 50) amount <- amount + 4.95
    amount
  }
))
```

```text
cart.R:3:9  add
  Cognitive complexity 2  (4 lines, depth 1)
  4 | if (!is.finite(price) || price < 0) stop("Invalid price")
    | ^^ +1  if
    |                       ^^ +1  ||

cart.R:7:11  total
  Cognitive complexity 2  (5 lines, depth 1)
  9 | if (amount > 0 && amount < 50) amount <- amount + 4.95
    | ^^ +1  if
    |                ^^ +1  &&
```

knalr scores both methods **2**, one point for the `if` and one
for the logical operator. jarl scores both methods **3**.

## Quoted R code and rlang

### Stored and evaluated expressions

The same `if` appears twice, but only the second line makes a choice.
The first stores the expression for later.

```r
rule <- quote(if (include_tax) gross else net)
amount <- eval(quote(if (include_tax) gross else net))
```

```text
rules.R:1:1  <script>
  Cognitive complexity 2  (2 lines, depth 1)
  2 | amount <- eval(quote(if (include_tax) gross else net))
    |                      ^^ +1  if
    |                                             ^^^^ +1  else
```

The same distinction applies to `rlang::expr()` and `rlang::eval_tidy()`.

```r
rule <- rlang::expr(if (include_tax) gross else net)
amount <- rlang::eval_tidy(rlang::expr(if (include_tax) gross else net))
```

```text
rules.R:1:1  <script>
  Cognitive complexity 2  (2 lines, depth 1)
  2 | amount <- rlang::eval_tidy(rlang::expr(if (include_tax) gross else net))
    |                                        ^^ +1  if
    |                                                               ^^^^ +1  else
```

knalr scores both scripts **2** for the `if` and `else` on the second
line. jarl scores both scripts **0**.

knalr skips stored code in `quote()`, `expression()`, `alist()`,
`substitute()`, `rlang::expr()`, `quo()`, `exprs()` and `quos()`.
It checks the environment argument of `substitute()` and recognises
one layer of direct evaluation with `eval()`, `eval.parent()`,
`rlang::eval_bare()` or `rlang::eval_tidy()`. It can't follow a stored
expression through a variable.

### Injection with `!!` and `!!!`

The choice between `gross` and `net` happens while `make_total()`
builds the expression. The sum runs later.

```r
make_total <- function(include_tax) {
  rlang::expr(sum(!!(if (include_tax) rlang::sym("gross") else rlang::sym("net"))))
}
```

```text
totals.R:1:15  make_total
  Cognitive complexity 2  (3 lines, depth 1)
  2 | rlang::expr(sum(!!(if (include_tax) rlang::sym("gross") else rlang::sym("net"))))
    |                    ^^ +1  if
    |                                                         ^^^^ +1  else
```

knalr and jarl both score `make_total()` **2**. knalr counts decisions
inside `!!` and `!!!` because those expressions run immediately.

## R Markdown and Quarto

knalr scores each R chunk separately. The `estimate` chunk scores **3** for
the two nested checks. The report keeps the chunk label and the
document's original line numbers.

````markdown
# Survey results

```{r}
#| label: estimate
if (nrow(responses) > 0) {
  if (weighted) {
    print(survey::svymean(~income, design))
  }
}
```
````

```text
survey.qmd:4:1  <chunk estimate>
  Cognitive complexity 3  (6 lines, depth 2)
  5 | if (nrow(responses) > 0) {
    | ^^ +1  if
  6 |   if (weighted) {
    |   ^^ +2  if inside if at 5:1
```

In an `.Rmd` file, the chunk label can also appear in the header,
as in `{r estimate}`. knalr reads simple labels and options in
[knitr headers](https://yihui.org/knitr/options/) and
[Quarto cells](https://quarto.org/docs/computations/execution-options.html).

Chunks with `eval=FALSE` or `#| eval: false` don't count. Hidden setup
chunks do. knalr skips inline R and other languages and never renders
the document. Invalid R in a checked chunk or a missing closing fence
makes the check incomplete.
