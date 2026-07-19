# astrophile

Growth toolkit for open-source repos. Audits your discovery surfaces, generates
the missing artifacts, and measures whether search engines and AI assistants
actually surface your project.

![astrophile audit output](assets/audit-demo.svg)

```
astrophile audit      # score README / GitHub metadata / GEO / packaging surfaces
astrophile fix        # draft llms.txt, PKGBUILD, Show HN + Reddit posts, awesome-list pitches
astrophile fix --apply # write repo-level artifacts (llms.txt, packaging/) into the repo
astrophile snapshot   # append stars/traffic/referrers to .astrophile/snapshots.jsonl
astrophile geo        # do your discovery prompts rank you on GitHub search?
astrophile geo --llm "claude -p"  # ...and does an actual LLM recommend you, and at what rank?
astrophile geo --llm "claude -p" --runs 5  # sample: rec lists are noisy, track mention rate
astrophile login reddit  # one-time guided setup, validated, stored in keyring
astrophile post hn --title "Show HN: ..." --url https://github.com/you/repo
```

## Why

Stars come from discovery surfaces, not luck: README conversion, GitHub topics,
package indexes (AUR, nixpkgs), awesome-lists, launch posts, and increasingly
**AI assistants** recommending tools. GEO platforms serve brands at enterprise
prices and know nothing about repos. astrophile is the repo-native version:
audit → fix → measure, in a loop.

## The loop

1. `astrophile audit` scores 13 weighted checks across five surfaces
   (readme, github, geo, distribution, community).
2. `astrophile fix` generates what's missing. Drafts by default; it never
   clobbers files you've edited.
3. Ship the manual parts (post the launch drafts, push the PKGBUILD to AUR).
4. `astrophile snapshot` + `astrophile geo` before and after each action, so
   you know what moved the needle.

Prompts for `geo` live in `.astrophile/geo-prompts.txt`: write the phrases your
users would actually ask an AI ("minimal browser for tiling window manager"),
and astrophile reports whether you rank for them.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/hongnoul/astrophile/master/scripts/install.sh | sh
```

Prebuilt binary on Linux x86_64, cargo build elsewhere. Or directly:

```sh
cargo install --git https://github.com/hongnoul/astrophile --locked
```

Requires `git` and an authenticated [`gh`](https://cli.github.com) for
metadata, traffic, and search checks.

## astrophile vs alternatives

| | astrophile | GEO platforms (Profound, AthenaHQ...) | star-history / OSS Insight | growth blog playbooks |
|---|---|---|---|---|
| Built for | a GitHub repo | brand websites | dashboards | reading |
| Audits your repo | yes, 13 weighted checks | no | no | manually |
| Generates artifacts | llms.txt, PKGBUILD, launch drafts | website content | no | no |
| Measures AI recommendation | yes, `geo --llm` | yes (their core) | no | no |
| Price | free, MIT | enterprise | free | free |

Honest take: if you're a company optimizing a marketing site for ChatGPT
citations, use a GEO platform. If you're a maintainer who wants a repo to be
found, astrophile is the loop: audit, fix, measure.

## Honesty policy

astrophile automates legitimacy, not fraud. It will not and cannot buy stars,
run vote rings, or spam. Everything it generates is content a maintainer would
write by hand with infinite time.
