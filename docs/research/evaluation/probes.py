"""Run the R-specific probes through the same analyzers as the packages."""
import shutil
import subprocess
import sys
from pathlib import Path

from measure import HERE, measure
from summarize import collect, write

root = Path(sys.argv[1]) / "patterns"
(root / "src").mkdir(parents=True, exist_ok=True)
shutil.copyfile(HERE / "patterns.R", root / "src" / "patterns.R")
(root / "paths.txt").write_text("patterns.R\n")
measure(root, str(Path(sys.argv[2]).resolve()))
subprocess.run(["Rscript", "--vanilla", HERE / "cyclomatic.R", root, *sys.argv[3:]], check=True)
rows = collect(root)
results = []
for r in rows.values():
    if r["nested"]:
        case = results[-1]
        case["nested_scores"] = (case["nested_scores"] + " " + str(r["score"])).strip()
        case["peak"] = max(case["peak"], r["score"])
    else:
        results.append(dict(case=r["name"], line=r["line"], outer=r["score"],
                            nested_scores="", peak=r["score"], jarl_outer=r["jarl"],
                            cyclocomp_outer=r["cyclocomp"]))
write(root / "patterns.csv", results)
