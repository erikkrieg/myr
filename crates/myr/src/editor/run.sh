control=$1
shift
attempt=0
while [ ! -f "$control/go" ]; do
    [ -d "$control" ] || exit 0
    attempt=$((attempt + 1))
    [ "$attempt" -lt 100 ] || exit 0
    sleep 0.1
done
"$@"
status=$?
printf '%s\n' "$status" > "$control/status.tmp"
mv "$control/status.tmp" "$control/status"
while [ -d "$control" ]; do sleep 0.1; done
exit "$status"
