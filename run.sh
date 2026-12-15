#!/usr/bin/env bash
# Factory: builds and runs it, in release unless told otherwise. Windows: run.ps1.
#
#   ./run.sh                             build, then play (solo runs its own server)
#   ./run.sh --clients 2                 two players: one hosts, the other joins
#   ./run.sh --server-only --name Test   only the dedicated server, found on the local network
#   ./run.sh --test --jobs 1             the tests, one at a time
#
# Options, the same in every Joko Games project:
#   --release       the release build (the default)
#   --debug         the debug build: quicker to rebuild
#   --test run the tests and stop (debug build unless --release is given); the rest of the
#                   line goes to cargo test: ./run.sh --test some_name
#   --check         run the checks of the CI, format and clippy, and stop
#   --build         build and stop
#   --skip-build    use what is already built
#   --server-only   only the server, in this terminal; the rest of the line goes to it
#   --clients N     N windows of the game at once
#   --jobs N        build and test with N jobs at most, to spare the machine
#   --help          this text
#
# Anything else goes to the program.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

release=true
profile_given=false
test=false
check=false
build_only=false
skip_build=false
server_only=false
clients=1
jobs=
rest=()

die() { echo "error: $*" >&2; exit 1; }
say() { printf '\033[36m==> %s\033[0m\n' "$*"; }
number() { [[ "${2-}" =~ ^[1-9][0-9]*$ ]] || die "$1 needs a number"; }

while (($#)); do
    case "$1" in
        --release) release=true; profile_given=true ;;
        --debug) release=false; profile_given=true ;;
        --test) test=true ;;
        --check) check=true ;;
        --build) build_only=true ;;
        --skip-build) skip_build=true ;;
        --server-only) server_only=true ;;
        --clients) number "$@"; clients=$2; shift ;;
        --jobs) number "$@"; jobs=$2; shift ;;
        -h | --help) awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$(basename "${BASH_SOURCE[0]}")"; exit 0 ;;
        *) rest+=("$1") ;;
    esac
    shift
done

if [[ -n "$jobs" ]]; then export CARGO_BUILD_JOBS=$jobs RUST_TEST_THREADS=$jobs; fi

run_cargo() { say "cargo $*"; cargo "$@"; }

started=()
cleanup() {
    for pid in ${started[@]+"${started[@]}"}; do
        kill "$pid" 2>/dev/null || true
    done
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# The odd expansions, here and below, keep bash 3 (macOS) quiet about empty arrays under set -u.
profile=debug
release_arg=()
if $release; then profile=release; release_arg=(--release); fi
exe=target/$profile/factory
server_exe=target/$profile/factory-server

if $check || $test; then
    if $check; then
        run_cargo fmt --all --check
        run_cargo clippy -p factory --all-targets -- -D warnings
        run_cargo clippy -p factory_shared -p factory_server --all-targets -- -D warnings
    fi
    if $test; then
        if ! $profile_given; then release_arg=(); fi
        run_cargo test --workspace ${release_arg[@]+"${release_arg[@]}"} ${rest[@]+"${rest[@]}"}
    fi
    exit 0
fi

if ! $skip_build; then
    if ! $server_only; then run_cargo build ${release_arg[@]+"${release_arg[@]}"} -p factory --bin factory; fi
    if $server_only || $build_only; then
        run_cargo build ${release_arg[@]+"${release_arg[@]}"} -p factory_server --bin factory-server
    fi
fi
if $build_only; then exit 0; fi

if $server_only; then
    [[ -x "$server_exe" ]] || die "$server_exe is missing: run without --skip-build"
    say 'running the server (Ctrl+C to stop)'
    exec "$server_exe" ${rest[@]+"${rest[@]}"}
fi
[[ -x "$exe" ]] || die "$exe is missing: run without --skip-build"

for ((n = 2; n <= clients; n++)); do
    say "starting window $n"
    # A profile of its own.
    FACTORY_DATA_DIR="$PWD/target/data-$n" "$exe" ${rest[@]+"${rest[@]}"} &
    started+=($!)
done

say "running $exe"
"$exe" ${rest[@]+"${rest[@]}"}
