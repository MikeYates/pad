#!/bin/sh
set -eu

export RUSTC_BOOTSTRAP=1
case "${RUSTFLAGS-}" in
    *"feature(drop_guard,trim_prefix_suffix)"*) ;;
    *)
        if [ -n "${RUSTFLAGS-}" ]; then
            RUSTFLAGS="$RUSTFLAGS "
        fi
        export RUSTFLAGS="${RUSTFLAGS-}-Zcrate-attr=feature(drop_guard,trim_prefix_suffix)"
        ;;
esac

exec cargo "$@"
