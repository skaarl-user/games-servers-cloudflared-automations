# GitHub settings

The owner must apply these settings one time. Only a repository administrator can change them.
The names come from the GitHub documentation on 2026-12-28. The [sources](#sources) are at the end.

## Plan limits

The repository is public. All the settings on this page are available for a public repository with GitHub Free.

> [!WARNING]
> With GitHub Free, a private repository has no rulesets.
> Before you make the repository private, get GitHub Pro or clear **Automatically delete head branches**.
> If you do not, GitHub can delete `develop` after you merge a session pull request.

## 1. Protect `main`

1. Open the [new branch ruleset page](https://github.com/skaarl-user/games-servers-cloudflared-automations/settings/rules/new?target=branch).
   The menu path is **Settings**, **Rulesets**, **New ruleset**, **New branch ruleset**.
2. Type `main` in "Ruleset name".
3. Set the enforcement status to **Active**.
4. Keep the "Bypass list" empty.
5. In "Target branches", select **Add a target**. Include the pattern `main`.
6. Set the rules in this table.
7. Click **Create**.

| Rule | Value |
|---|---|
| Restrict deletions | On |
| Block force pushes | On |
| Require a pull request before merging | On |
| Required approvals | 0 |
| Allowed merge methods | Merge only |
| Require linear history | Off |
| Require status checks to pass | Off |

## 2. Protect `develop`

Do the same steps again with the name `develop` and the pattern `develop`. Use this table:

| Rule | Value |
|---|---|
| Restrict deletions | On |
| Block force pushes | On |
| Require a pull request before merging | On |
| Required approvals | 0 |
| Allowed merge methods | Squash only |
| Require status checks to pass | Off |

Do this step before step 3. The "Restrict deletions" rule prevents the automatic deletion of `develop`.

## 3. Delete the merged branches automatically

1. Open [Settings, General](https://github.com/skaarl-user/games-servers-cloudflared-automations/settings).
2. Find the "Pull Requests" section.
3. Select **Automatically delete head branches**.
4. Keep **Allow merge commits** and **Allow squash merging** selected.

## 4. Make the releases immutable

1. Open [Settings, General](https://github.com/skaarl-user/games-servers-cloudflared-automations/settings).
2. Find the "Releases" section.
3. Select **Enable release immutability**.

This setting applies only to future releases. Set it before the first release.
You can still change the title, the notes, and the pre-release label of an immutable release.

## Why these values

- GitHub does not let an author approve their own pull request. One required approval could thus block all merges.
- The merge methods prevent a squash into `main` and a merge commit into `develop`.
- A linear history does not permit merge commits. Thus, that rule must stay off for `main`.
- There are no mandatory status checks, because the checks do not run on GitHub Actions for each pull request.

## Limit of these rules

Claude uses the GitHub access of the owner. A ruleset cannot tell the difference between the owner and Claude.
The rule "only the owner merges into `main`" thus depends on `CLAUDE.md`, not on GitHub.

## Sources

- [Available rules for rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)
- [Creating rulesets for a repository](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/creating-rulesets-for-a-repository)
- [Managing the automatic deletion of branches](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-the-automatic-deletion-of-branches)
- [Preventing changes to your releases](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/establish-provenance-and-integrity/prevent-release-changes)
- [Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)
