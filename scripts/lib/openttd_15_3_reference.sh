#!/usr/bin/env bash
# La instrumentación histórica sólo funciona con el código de OpenTTD 15.3.
# shellcheck source=openttd_reference.sh
source "$(dirname "${BASH_SOURCE[0]}")/openttd_reference.sh"

openttd_manifest_path() {
  echo "$1/docs/parity/openttd-reference-15.3.json"
}
