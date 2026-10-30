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

Create a separate `release-publication` environment restricted to `main` for
the manual publisher. Its workflow uses only the repository token, not signing
keys. Apply the owner's chosen environment reviewers before enabling writes.

| Environment variable | Value |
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

| Environment secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE_P12` | Base64-encoded PKCS#12 export containing the Developer ID Application certificate and private key |
| `APPLE_CERTIFICATE_PASSWORD` | Password protecting that export |
| `APPLE_APP_PASSWORD` | Apple app-specific password for notarization |

## Azure Artifact Signing

1. Select the owner's intended personal Azure subscription before provisioning.
   Individual validation requires an **Individual** billing account whose legal
   name and sold-to address match the owner's identification. Create a Basic
   Artifact Signing account in a supported region and complete **individual
   Public Trust identity validation**. The owner has confirmed US eligibility.
   Creating the account incurs the service's subscription charge; confirm the
   current price before provisioning.
2. Create a Public Trust certificate profile from that validated identity.
3. Create a Microsoft Entra application/service principal for this repository's
   release workflow. Add a GitHub OIDC federated credential with issuer
   `https://token.actions.githubusercontent.com`, audience
   `api://AzureADTokenExchange`, and subject
   `repo:OWNER/REPOSITORY:environment:release-signing`.
4. Grant **Artifact Signing Certificate Profile Signer** on that certificate
   profile. The workflow needs signing access, not subscription administration.
5. Populate the Azure environment variables above. No Azure client secret is
   needed: GitHub exchanges its OIDC token through `azure/login`.

See Microsoft's [account setup](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)
and [signing integration](https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-signing-integrations).

## Apple Developer ID

1. Use the existing paid Apple membership. Obtain a **Developer ID Application**
   certificate and its private key on a trusted Mac; this is the certificate for
   direct distribution outside the Mac App Store.
2. Export the identity from Keychain Access as a password-protected `.p12`, then
   enter its base64 encoding and password directly in the environment secrets.
3. Create an app-specific password for notarization and add it as
   `APPLE_APP_PASSWORD`. Add the email, team ID and signing identity as variables.

Each hosted Mac uses its own temporary keychain. The workflow signs both native
executables and the DMG, submits to Apple, staples the ticket, verifies the
configured team and Gatekeeper acceptance, then exercises installation and
owned-only removal. The temporary certificate export and keychain are removed
when the job finishes.

## Verification and public cutover

Configure the settings before requesting a signed candidate. Missing settings
must fail; a signed request never falls back to an unsigned package. Review the
candidate's frozen checksum-list digest before publication.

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
