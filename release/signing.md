# Release signing setup

Use the existing personal Apple Developer membership and an individual Azure
Artifact Signing account. Repository ownership and certificate ownership are
separate; a future organization can replace these settings without changing
the package format.

Account creation, identity verification, paid resources, certificate export and
public repository/package visibility are owner actions. Keep private keys,
certificate passwords and Apple app-specific passwords out of chat and source
control. Enter them directly in GitHub's environment secrets.

## GitHub environment

Create `release-signing`, restricted to the `main` branch. Signed candidate
builds also reject a different workflow branch or source commit. Ordinary
unsigned checks use no signing credentials.

For the single-approval workflow leave signing without a reviewer prompt.
Use a separate `release-publication` environment restricted to `main` with
a required reviewer. Disable administrator bypass. When the release owner
also starts the workflow, allow that reviewer to approve their own deployment.
Only this environment gets tap dispatch access. GitHub prompts once for it.
The workflow verifies the review history independently before exposing the
prerelease.

### Version preparation

Enable squash merges, automatic branch deletion and **Allow GitHub Actions
to create and approve pull requests** on the source repository. The release
job uses its repository token to create the version PR. It never approves
a PR or bypasses a repository rule. Ensure the version PR can merge after
the existing Ubuntu checks succeed without a second human approval.
The controller [dispatches checks explicitly](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow)
on that branch and verifies the exact head before merge. A bot-created PR
event alone can leave a workflow waiting for manual approval.

### Tap access

1. Install a dedicated GitHub App on **spacesuitdev/homebrew-spacesuit only**.
   Grant Actions read/write and Contents read. In the source repository's
   `release-publication` environment set two secrets, `TAP_APP_CLIENT_ID`
   for the App client ID and `TAP_APP_PRIVATE_KEY` for the PEM private key.
   The workflow uses short-lived installation tokens. The second token
   has read access only.
2. In the tap repository set Actions variable `SPACESUIT_RELEASE_BOT` to
   the app login including `[bot]`. Enable **Allow GitHub Actions to create
   and approve pull requests**, squash merges and automatic deletion of
   merged branches. Permit the tested metadata PR to merge without a second
   human approval. Only the tap workflow gets write access to its contents
   and packages. The source App cannot edit the formula directly.
3. Enable Actions on both repositories at cutover. Grant the respective
   workflows package access. Verify public visibility for the four image
   packages and the Homebrew bottle package separately. Newly created
   packages can require an owner visibility change on first use. Anonymous
   checks stop until those packages are available.

### Signing credentials

GitHub Free/Pro/Team supports required environment reviewers only for public
repositories ([GitHub environment rules](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments)).
While preparation remains private, keep both environments
restricted to the exact `main` branch and leave signing permission unassigned
until the certificate profile is verified. At the approved public cutover,
configure the owner's review rule before dispatching publication.

Store all the following values as **environment secrets** in
`release-signing`. GitHub can print ordinary configuration variables in
step headers. Both the account identifiers and the credentials need
masking. The public certificate on a signed download still identifies
its signer.

| Environment secret | Value |
| --- | --- |
| `AZURE_CLIENT_ID` | Application/client ID of the signing identity |
| `AZURE_TENANT_ID` | Microsoft Entra tenant ID |
| `AZURE_SUBSCRIPTION_ID` | Subscription containing the signing account |
| `AZURE_SIGNING_ENDPOINT` | Regional Artifact Signing HTTPS endpoint |
| `AZURE_SIGNING_ACCOUNT` | Artifact Signing account name |
| `AZURE_SIGNING_PROFILE` | Public Trust certificate profile name |
| `WINDOWS_SIGNER_SUBJECT` | Exact certificate subject shown by the validated profile |
| `APPLE_ID` | Existing Apple Developer account email |
| `APPLE_TEAM_ID` | Developer team ID |
| `APPLE_SIGNING_IDENTITY` | Developer ID Application certificate identity or SHA-1 fingerprint |
| `APPLE_CERTIFICATE_P12` | Base64-encoded PKCS#12 export containing the Developer ID Application certificate and private key |
| `APPLE_CERTIFICATE_PASSWORD` | Password protecting that export |
| `APPLE_APP_PASSWORD` | Apple app-specific password for notarization |

## Azure Artifact Signing

1. Select the existing Azure subscription and Artifact Signing account.
   Verify individual Public Trust identity validation.
2. Confirm the Public Trust certificate profile and its exact subject.
3. Check the signing application's Microsoft Entra federated credential.
   The GitHub OIDC credential must use issuer
   `https://token.actions.githubusercontent.com`, audience
   `api://AzureADTokenExchange`, and the repository's actual
   [OIDC subject](https://docs.github.com/en/actions/reference/security/oidc#immutable-subject-claims).
   For immutable claims use
   `repo:OWNER@OWNER_ID/REPOSITORY@REPOSITORY_ID:environment:release-signing`.
   Verify the existing app and profile before provisioning anything.
4. Grant **Artifact Signing Certificate Profile Signer** on that certificate
   profile. The workflow needs signing access, not subscription administration.
5. Set the Azure entries above as environment secrets. GitHub exchanges
   its OIDC token through `azure/login` without an Azure client secret.
   The login step disables Azure CLI output to keep account details out
   of the log. The next step requests the Artifact Signing access token
   while the GitHub assertion is still valid. The Azure CLI caches it on
   the runner so signing can use it after compilation. No token is printed
   or passed through workflow outputs.

See Microsoft's [account setup](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)
and [signing integration](https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-signing-integrations).

## Apple Developer ID

1. Use the existing paid Apple membership. Obtain a **Developer ID Application**
   certificate and its private key on a trusted Mac; this is the certificate for
   direct distribution outside the Mac App Store.
2. Export the identity from Keychain Access as a password-protected `.p12`, then
   enter its base64 encoding and password directly in the environment secrets.
3. Create an app-specific password for notarization and add it as
   `APPLE_APP_PASSWORD`. Store the email, team ID and signing identity as secrets too.

Each hosted Mac uses its own temporary keychain. The workflow signs both native
executables and the DMG, submits to Apple, staples the ticket, verifies the
configured team and Gatekeeper acceptance, then exercises installation and
owned-only removal. The temporary certificate export and keychain are removed
when the job finishes.

## Verification and public cutover

Configure these settings once before using the
[release skill or Actions button](README.md#signed-public-publication).
Missing settings fail the run. A signed request never falls back to an
unsigned package. Review the candidate's frozen checksum-list digest
before publication.

The public candidate also generates GitHub artifact attestations. On
Free/Pro/Team accounts, that requires the approved source repository to be
public; private attestation generation requires Enterprise Cloud. Resolve the
source cutover before requesting that candidate, rather than paying for builds
that cannot finish their attestation step.

Public publication additionally requires the source repository, Homebrew tap
and four image packages to be public, and the tap's current-source bottles to
have passed its anonymous installation checks. Change visibility only as a
separate, deliberate owner operation. The publisher never changes visibility.

A configured workflow is not proof of working credentials. Record a successful
signed Windows build, both notarized Mac builds, artifact verification and
anonymous package/image/Homebrew consumption before describing the release
pipeline as operational.

## Resume after account preparation

1. In the owner's existing Artifact Signing account, complete individual Public
   Trust identity validation. Use the existing account and subscription; do not
   create a second billing scope or signing account.
2. Create the Public Trust certificate profile. Record its exact certificate
   subject and set `AZURE_SIGNING_PROFILE` and `WINDOWS_SIGNER_SUBJECT` in
   `release-signing`.
3. Grant the existing GitHub signing service principal **Artifact Signing
   Certificate Profile Signer** on that profile only. Verify its federated
   subject still names this repository and `release-signing`; repository
   transfer or renaming requires updating this subject deliberately.
4. Set all six Apple secrets listed above. Before uploading the certificate,
   confirm it contains the private key and belongs to the intended team.
5. Complete the source-publication review and environment review rule before
   running the signed candidate from the reviewed `main`. Do not turn a
   private attestation limitation into an unsigned public release.

When migrating an existing installation, copy the values to secrets in
the same GitHub environments before removing the ordinary variables.
Check the secret names and branch restrictions without printing values.
Keep the public bot login in the tap as a variable. During the first signed
run, check the logs for unmasked account details before approving publication.
