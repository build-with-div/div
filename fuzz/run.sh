#!/usr/bin/env bash
# Run fuzz targets with the seeds, dictionary and limits of targets.txt.
#   ./run.sh SECONDS [TARGET...]      every listed target without a name
# Set TOOLCHAIN to cargo's toolchain argument, such as +nightly-2026-09-01.
# Every target runs, and the script fails if one of them did.
set -euo pipefail
cd "$(dirname "$0")"
seconds=$1
shift
wanted=" $* "
failed=()
ran=0
while read -r name longest dictionary folders; do
  [[ "$name" == "#"* ]] && continue
  [[ $# -gt 0 && "$wanted" != *" $name "* ]] && continue
  ran=$((ran + 1))
  corpora=("corpus/$name")
  mkdir -p "corpus/$name"
  for folder in $folders; do
    [[ "$folder" == - ]] || corpora+=("../$folder")
  done
  options=(-max_total_time="$seconds" -max_len="$longest" -timeout=20 -rss_limit_mb=3072 -malloc_limit_mb=1024)
  [[ "$dictionary" == - ]] || options+=(-dict="dictionaries/$dictionary.dict")
  echo "::group::$name"
  # shellcheck disable=SC2086
  cargo ${TOOLCHAIN:-} fuzz run "$name" "${corpora[@]}" -- "${options[@]}" </dev/null || failed+=("$name")
  echo "::endgroup::"
done <targets.txt
if [[ $# -gt 0 && $ran -ne $# ]]; then
  echo "unknown target among: $*" >&2
  exit 2
fi
if [[ ${#failed[@]} -gt 0 ]]; then
  echo "failed: ${failed[*]}" >&2
  exit 1
fi
