# Security Policy

## Supported versions

Only the latest release of Nexzora Planner for Windows receives security fixes. Installed apps update themselves through the signed updater, so please make sure you are on the newest version before reporting.

## Reporting a vulnerability

Please **do not** open a public issue, discussion, or pull request for a security problem.

Report it privately through GitHub instead:

1. Open the repository's **Security** tab.
2. Choose **Report a vulnerability**, which creates a private security advisory.
3. Describe the problem, the affected version, and the steps to reproduce it. Include proof-of-concept code or screenshots if you have them.

Only the maintainers can see the report. You can expect:

- an acknowledgement within **3 working days**;
- an assessment and a plan (fix, mitigation, or reasons it is not a vulnerability) within **14 days**;
- a fixed release as soon as it is ready, and credit in the release notes if you want it.

Please give us a reasonable time to release a fix before you disclose anything publicly.

### In scope

- The desktop shell in this repository: the Rust code, the bridge script (`window.__NEXZORA_DESKTOP__`), the bundled pages, the capabilities, and the build and release workflows.
- Examples: getting the main window to load a page other than `https://plan.nexzora.lk`, calling desktop commands from another origin, abusing `nexzora-planner://` deep links, leaking the PKCE verifier or state, bypassing the updater's signature check, and weaknesses in the CI / release pipeline.

Problems in the Nexzora web services (`plan.nexzora.lk`, `nexzora.lk`, the API) can be reported the same way. We will route them to the right project.

## Suspected code-signing certificate misuse

Releases are signed through SignPath.io with a certificate issued by SignPath Foundation, once the signing application is approved (see the "Code Signing Policy" in README.md). Every signed binary is built only by this repository's public GitHub Actions workflows, and every release is approved by hand.

If you find a file signed with our certificate that does **not** come from a release on this repository's [Releases page](https://github.com/nextdeveloperdev/nexzora-planner-desktop/releases), or you think the certificate or the signing process has been misused:

1. Report it privately as described above (Security → Report a vulnerability). Include the file name, its SHA-256 hash, and where you found it.
2. Also tell SignPath Foundation, which issues and can revoke the certificate: see [signpath.org](https://signpath.org) for its contact details.

Do not run the suspicious file.
