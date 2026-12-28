set -eu
for version in 2.10.5 3.0.0-beta.6; do
  for mode in default custom; do
    python3 -Bu "$QA/upgrade.py" "$version" 3.0.0-beta.7 "$mode"
  done
done
