# Report a vulnerability in Myr

**Keep the details private.** Avoid issues, pull requests, comments and
public patches, even to request a reporting channel.

1. In the affected repository, open **Security**. If **Report a vulnerability**
   is available, confirm the destination and that the report is private before
   submitting.
2. If that option is missing, use an existing private channel only if the
   owner has designated it for security reports. If you have no verified
   channel, **keep the report offline and check this policy again later**.
   Do not guess an address from commit metadata.

## What to include

Give the affected crate, tool or editor integration, the source revision,
platform, impact and a minimal example using fictional data. Explain
what the user must do to trigger it and any workaround you have verified.
For editor issues, include the server and runtime revisions.
Keep credentials, personal paths, real documents and raw terminal recordings
out of the report.

If a sample app is also affected, identify it in the same private report.
The repository owner coordinates investigation and fixes across the two
projects. Only the owner can authorize disclosure.
The [release policy](docs/releases.md) describes the maintenance scope.
For ordinary bugs, see [Support](SUPPORT.md).
