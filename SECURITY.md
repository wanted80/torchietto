# Security policy

The latest published release receives security fixes. Report suspected vulnerabilities privately through the repository's GitHub Security tab. Include the affected version, platform, expected behavior, observed impact, and a minimal example using material you can share privately.

Torchietto validates source data and escapes interpolated author fields. Theme templates and scripts are authored code. Review imported overrides before building them. Preview binds to loopback by default. The operator of the static host controls HTTPS, access policy, and response headers.

The release workflow tests the tagged revision, extracts and executes each native archive on its platform, uploads SHA-256 files to the draft, and publishes after every platform succeeds. Obtain the archive and checksum from the intended release and verify them before installation.
