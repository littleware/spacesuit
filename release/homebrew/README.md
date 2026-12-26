# Homebrew release checks

The dedicated tap builds the CLI from locked source and creates native bottles.
The standalone Mac installer has its own DMG verification. Neither precheck
publishes a release, creates a tag or uploads a bottle to a registry.

## Quick macOS

Select `homebrew_precheck` and supply the reviewed full tap commit as
`tap_revision`. The workflow freezes one source revision, builds both Linux
helpers and verifies the bundle before the bottle build. By default both
Mac architectures run. Select `homebrew_intel_only` when the same revision
has been checked on a local Apple Silicon Mac. Keep that local result with
the Intel run.

Hosted checks use `spacesuitdev/homebrew-spacesuit`. If private repository
policy allows deploy keys, a temporary read-only
deploy key for that tap goes in the source repository's
`HOMEBREW_PRECHECK_KEY` Actions secret for the check. Only the tap checkout
uses it. Remove the key and secret after the check. If policy prevents this,
use clean local checkouts on the matching hardware. Public checks need
no deploy key. The formula
receives the source repository name and a local Git mirror of the checkout
in a disposable Homebrew cache.

Each Mac runner uses the tap's reviewed Homebrew core snapshot for bottled
build tools. Keep its pin aligned with the tap when refreshing dependencies.
The tap's own release workflow still verifies actual downloads and provenance.

Select `package_precheck` independently to exercise installation, integrity
and removal of the standalone unsigned DMG. `retain_packages` retains only
those standalone packages. When neither distribution is requested, the
workflow runs the normal Mac workspace checks.

## Local native check

Use a clean Mac with Homebrew, Python 3.11 or newer, Docker and clean
checkouts of the source and tap. The selected source commit must be
available to Git. Keep private access in Git configuration. Do not embed
credentials in the formula or URLs. The tap refuses an existing Spacesuit
keg or command in the test prefix.

```sh
export SPACESUIT_SOURCE_REPOSITORY=OWNER/REPOSITORY
bash release/homebrew/smoke.sh "$TAP_CHECKOUT" "$REVIEWED_TAP_COMMIT"
```

The script builds the Linux helpers locally. To reuse the verified build
from the same revision, set `SPACESUIT_COLLABORATION_BUNDLE` to its absolute
file path and `SPACESUIT_COLLABORATION_BINDING` to the value provided by
the trusted producer. A mismatch stops the check before installation.

The tap builds and pours the bottle, tests it, reinstalls it, repeats the
tests and verifies removal. Its tests cover revision, architecture, bundle
binding, completions, notices and valid and invalid configuration. Use the
printed bottle directory only for local verification. Its temporary formula
references local files. This check cannot establish public availability,
signing, notarization or installation at another prefix.
