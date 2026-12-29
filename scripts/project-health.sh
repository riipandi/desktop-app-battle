#!/usr/bin/env bash
# Project health metrics (criteria F) from GitHub and crates.io.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

MAX_COMMIT_PAGES="${HEALTH_MAX_COMMIT_PAGES:-50}"
MAX_RELEASE_PAGES="${HEALTH_MAX_RELEASE_PAGES:-5}"
MAX_TAG_PAGES="${HEALTH_MAX_TAG_PAGES:-5}"
ISSUE_SAMPLE="${HEALTH_ISSUE_SAMPLE:-50}"
ISSUE_MIN_AGE_DAYS="${HEALTH_ISSUE_MIN_AGE_DAYS:-3}"
UA="project-health-script" # generic on purpose: no project or personal details

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME <key>

Collect project health data for one framework (rune, cpui, gpui, or gpui-fast):

  rune  anomalyco/rune
  cpui  DEEIX-AI/cpui
  gpui  zed-industries/zed, commits restricted to crates/gpui, issues restricted to the
        label area:gpui, plus the crates.io crate "gpui"
  gpui-fast  longbridge/gpui-fast, plus the crates.io crate "gpui-fast"; issues are disabled
        on that repository, so the issue response section is skipped

Metrics (docs/criteria.md section F):
  repository       stars, forks, license, created_at, pushed_at, archived
  bus factor       contributors with at least 10 commits in the last 6 months, and the share
                   of the top contributor (bot accounts excluded; commits without a GitHub
                   login are grouped by author name)
  release cadence  GitHub releases (non-draft) and tags in the last 12 months; for gpui also
                   crates.io versions published in the last 12 months
  issue response   median time to first response for issues opened in the last 90 days: the
                   first comment by someone other than the author and not a bot. Up to
                   $ISSUE_SAMPLE issues are sampled evenly across the window. Issues younger than
                   $ISSUE_MIN_AGE_DAYS days are excluded so that very new issues do not look unanswered.
                   Issues with no response are counted separately, not in the median.

Output: results/<date>/<key>-health.json

Requires gh (logged in: gh auth login), jq, curl. GitHub allows 5,000 API calls per hour
for authenticated users and 30 search calls per minute. One run uses roughly 60 to 120
calls. The script checks the remaining quota first and stops if it is below 300.

Limits (override with environment variables):
  HEALTH_MAX_COMMIT_PAGES   $MAX_COMMIT_PAGES pages of 100 commits; the result says "truncated" if hit
  HEALTH_MAX_RELEASE_PAGES  $MAX_RELEASE_PAGES
  HEALTH_MAX_TAG_PAGES      $MAX_TAG_PAGES
  HEALTH_ISSUE_SAMPLE       $ISSUE_SAMPLE
  HEALTH_ISSUE_MIN_AGE_DAYS $ISSUE_MIN_AGE_DAYS
  RESULTS_DIR               output directory (default: results/<YYYY-MM-DD>)

Options:
  -h, --help   Show this help
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
KEY="${POS[0]}"

REPO="" REPO_PATH="" CRATE="" ISSUE_LABEL="" ISSUES_DISABLED=""
case "$KEY" in
  rune) REPO="anomalyco/rune" ;;
  cpui) REPO="DEEIX-AI/cpui" ;;
  gpui)
    REPO="zed-industries/zed"
    REPO_PATH="crates/gpui"
    CRATE="gpui"
    ISSUE_LABEL="area:gpui"
    ;;
  gpui-fast)
    REPO="longbridge/gpui-fast"
    CRATE="gpui-fast"
    ISSUES_DISABLED=1 # has_issues is false: CONTRIBUTING.md "Issues are not open for now"
    ;;
  *) die "unknown key '$KEY' (expected one of: rune, cpui, gpui, gpui-fast)" ;;
esac
OWNER="${REPO%%/*}"
NAME="${REPO##*/}"

require_jq
require_tool gh "Install it with: brew install gh, then: gh auth login"
require_tool curl
gh api rate_limit >/dev/null 2>&1 || die "gh cannot reach the GitHub API. Is it logged in? Run: gh auth login"
require_pos_int "HEALTH_MAX_COMMIT_PAGES" "$MAX_COMMIT_PAGES"
require_pos_int "HEALTH_MAX_RELEASE_PAGES" "$MAX_RELEASE_PAGES"
require_pos_int "HEALTH_MAX_TAG_PAGES" "$MAX_TAG_PAGES"
require_pos_int "HEALTH_ISSUE_SAMPLE" "$ISSUE_SAMPLE"
require_uint "HEALTH_ISSUE_MIN_AGE_DAYS" "$ISSUE_MIN_AGE_DAYS"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/project-health.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# iso_ago <number> <d|m>: UTC timestamp that long ago (BSD and GNU date).
iso_ago() {
  if is_darwin; then
    date -u -v-"$1""$2" +%Y-%m-%dT%H:%M:%SZ
  elif [[ "$2" == "m" ]]; then
    date -u -d "$1 months ago" +%Y-%m-%dT%H:%M:%SZ
  else
    date -u -d "$1 days ago" +%Y-%m-%dT%H:%M:%SZ
  fi
}

SINCE_6M="$(iso_ago 6 m)"
SINCE_12M="$(iso_ago 12 m)"
SINCE_90D="$(iso_ago 90 d)"
NEWEST_ISSUE="$(iso_ago "$ISSUE_MIN_AGE_DAYS" d)"

core_remaining() {
  gh api rate_limit --jq '.resources.core.remaining'
}

REMAINING_BEFORE="$(core_remaining)"
if [[ "$REMAINING_BEFORE" -lt 300 ]]; then
  reset="$(gh api rate_limit --jq '.resources.core.reset')"
  die "GitHub API quota too low ($REMAINING_BEFORE calls left); resets at $(date -r "$reset" 2>/dev/null || date -d "@$reset")"
fi
info "$KEY: $REPO${REPO_PATH:+ (path $REPO_PATH)}; API calls left: $REMAINING_BEFORE"

# section <function> [args]: run a collector; on failure emit {"error": "..."} so one
# failing section (for example a search timeout) does not discard the rest.
section() {
  local out
  if out="$("$@" 2>"$WORK/section.err")"; then
    printf '%s' "$out"
  else
    warn "section $1 failed: $(tail -n 3 "$WORK/section.err" | tr '\n' ' ')"
    jq -cn --arg e "$(tail -n 3 "$WORK/section.err" | tr '\n' ' ')" '{error: $e}'
  fi
}

# ---- repository --------------------------------------------------------------
collect_repo() {
  gh api "repos/$REPO" | jq -c '{
    full_name, html_url, description, default_branch, archived, fork,
    stars: .stargazers_count, forks: .forks_count, open_issues_and_prs: .open_issues_count,
    license_spdx: (.license.spdx_id // null), license_name: (.license.name // null),
    created_at, pushed_at}'
}

# ---- bus factor --------------------------------------------------------------
collect_commits() {
  local file="$WORK/commits.tsv" page lines path_q="" truncated=false
  : >"$file"
  [[ -z "$REPO_PATH" ]] || path_q="&path=$REPO_PATH"
  for ((page = 1; page <= MAX_COMMIT_PAGES; page++)); do
    gh api "repos/$REPO/commits?since=$SINCE_6M&per_page=100&page=$page$path_q" \
      --jq '.[] | [(.author.login // ("name:" + .commit.author.name)), .commit.author.date] | @tsv' \
      >"$WORK/page.tsv"
    cat "$WORK/page.tsv" >>"$file"
    lines="$(wc -l <"$WORK/page.tsv" | tr -d ' ')"
    [[ "$lines" -ge 100 ]] || break
    [[ $page -lt $MAX_COMMIT_PAGES ]] || truncated=true
  done
  jq -R -s -c --arg since "$SINCE_6M" --arg path "$REPO_PATH" --argjson truncated "$truncated" '
    [split("\n")[] | select(length > 0) | split("\t") | {author: .[0]}] as $all
    | ([$all[] | select(.author | endswith("[bot]") | not)]) as $humans
    | ($humans | group_by(.author) | map({author: .[0].author, commits: length}) | sort_by(-.commits)) as $by
    | ($humans | length) as $total
    | {
        since: $since,
        path: (if $path == "" then null else $path end),
        truncated: $truncated,
        commits_total: $total,
        bot_commits_excluded: (($all | length) - $total),
        contributors_total: ($by | length),
        contributors_ge_10_commits: ($by | map(select(.commits >= 10)) | length),
        top_contributor: ($by[0].author // null),
        top_contributor_commits: ($by[0].commits // 0),
        top_contributor_share_pct: (if $total > 0 then (($by[0].commits * 1000 / $total | round) / 10) else null end),
        top3_share_pct: (if $total > 0 then (([$by[0:3][].commits] | add) * 1000 / $total | round) / 10 else null end),
        top_contributors: $by[0:15]
      }' "$file"
}

# ---- release cadence ---------------------------------------------------------
collect_releases() {
  local page count_page oldest
  : >"$WORK/releases.jsonl"
  for ((page = 1; page <= MAX_RELEASE_PAGES; page++)); do
    gh api "repos/$REPO/releases?per_page=100&page=$page" \
      --jq '.[] | {tag: .tag_name, published_at, draft, prerelease}' >"$WORK/page.jsonl"
    cat "$WORK/page.jsonl" >>"$WORK/releases.jsonl"
    count_page="$(wc -l <"$WORK/page.jsonl" | tr -d ' ')"
    [[ "$count_page" -ge 100 ]] || break
    oldest="$(tail -n1 "$WORK/page.jsonl" | jq -r '.published_at // ""')"
    [[ -z "$oldest" || "$oldest" > "$SINCE_12M" ]] || break
  done
  jq -s -c --arg since "$SINCE_12M" '
    [.[] | select(.draft | not)] as $r
    | [$r[] | select(.published_at != null and .published_at >= $since)] as $recent
    | {
        since: $since,
        releases_last_12m: ($recent | length),
        prereleases_last_12m: ($recent | map(select(.prerelease)) | length),
        latest_release: ($r[0] // null),
        recent_tags: ($recent[0:10] | map(.tag))
      }' "$WORK/releases.jsonl"
}

collect_tags() {
  local query page after="" has_next
  # shellcheck disable=SC2016  # GraphQL variables, not shell expansions
  query='query($owner: String!, $name: String!, $after: String) {
    repository(owner: $owner, name: $name) {
      refs(refPrefix: "refs/tags/", first: 100, after: $after,
           orderBy: {field: TAG_COMMIT_DATE, direction: DESC}) {
        totalCount
        pageInfo { hasNextPage endCursor }
        nodes { name target { __typename
          ... on Commit { committedDate }
          ... on Tag { tagger { date } target { __typename ... on Commit { committedDate } } } } }
      }
    }
  }'
  : >"$WORK/tags.jsonl"
  local total=0 oldest
  for ((page = 1; page <= MAX_TAG_PAGES; page++)); do
    if [[ -z "$after" ]]; then
      gh api graphql -f query="$query" -F owner="$OWNER" -F name="$NAME" >"$WORK/page.json"
    else
      gh api graphql -f query="$query" -F owner="$OWNER" -F name="$NAME" -F after="$after" >"$WORK/page.json"
    fi
    total="$(jq '.data.repository.refs.totalCount' "$WORK/page.json")"
    jq -c '.data.repository.refs.nodes[]
      | {tag: .name, date: (.target.tagger.date // .target.committedDate // .target.target.committedDate // null)}' \
      "$WORK/page.json" >"$WORK/page.jsonl"
    cat "$WORK/page.jsonl" >>"$WORK/tags.jsonl"
    has_next="$(jq -r '.data.repository.refs.pageInfo.hasNextPage' "$WORK/page.json")"
    [[ "$has_next" == "true" ]] || break
    oldest="$(tail -n1 "$WORK/page.jsonl" | jq -r '.date // ""')"
    [[ -z "$oldest" || "$oldest" > "$SINCE_12M" ]] || break
    after="$(jq -r '.data.repository.refs.pageInfo.endCursor' "$WORK/page.json")"
  done
  jq -s -c --arg since "$SINCE_12M" --argjson total "$total" '
    [.[] | select(.date != null and .date >= $since)] as $recent
    | {since: $since, tags_total: $total, tags_last_12m: ($recent | length),
       recent_tags: ($recent[0:10] | map(.tag))}' "$WORK/tags.jsonl"
}

collect_crates_io() {
  [[ -n "$CRATE" ]] || {
    printf 'null'
    return 0
  }
  curl -fsS -A "$UA" "https://crates.io/api/v1/crates/$CRATE" >"$WORK/crate.json"
  sleep 1 # crates.io asks for at most one request per second
  curl -fsS -A "$UA" "https://crates.io/api/v1/crates/$CRATE/reverse_dependencies?per_page=1" >"$WORK/rdeps.json"
  jq -c --arg since "$SINCE_12M" --slurpfile r "$WORK/rdeps.json" '
    [.versions[] | select(.yanked | not)] as $v
    | {
        crate: .crate.name,
        max_version: .crate.max_version,
        created_at: .crate.created_at,
        updated_at: .crate.updated_at,
        downloads: .crate.downloads,
        recent_downloads: .crate.recent_downloads,
        repository: .crate.repository,
        license: (.versions[0].license // null),
        versions_total: (.versions | length),
        versions_last_12m: ([$v[] | select(.created_at >= $since)] | length),
        latest_version_published_at: (.versions[0].created_at // null),
        recent_versions: ([$v[] | select(.created_at >= $since)][0:10] | map({num, created_at})),
        reverse_dependencies: ($r[0].meta.total // null)
      }' "$WORK/crate.json"
}

# ---- issue response ----------------------------------------------------------
collect_issues() {
  local q page total=0 label_q="" i n comments
  if [[ -n "$ISSUES_DISABLED" ]]; then
    jq -cn '{skipped: true, issues_in_window: null, median_hours_to_first_response: null,
      answered_pct: null, note: "issues are disabled on this repository, so there is no response time to measure"}'
    return 0
  fi
  [[ -z "$ISSUE_LABEL" ]] || label_q=" label:\"$ISSUE_LABEL\""
  q="repo:$REPO is:issue created:${SINCE_90D%%T*}..${NEWEST_ISSUE%%T*}$label_q"
  : >"$WORK/issues.jsonl"
  # Three pages (300 issues) are enough to pick an even sample of up to 50.
  for ((page = 1; page <= 3; page++)); do
    gh api -X GET search/issues -f q="$q" -f sort=created -f order=desc -f per_page=100 -f page="$page" \
      >"$WORK/search.json"
    total="$(jq '.total_count' "$WORK/search.json")"
    jq -c '.items[] | {number, created_at, state, comments, author: .user.login, author_type: .user.type}' \
      "$WORK/search.json" >>"$WORK/issues.jsonl"
    [[ "$(jq '.items | length' "$WORK/search.json")" -ge 100 ]] || break
    sleep 2 # stay well under the search limit of 30 requests per minute
  done
  # Even sample across the fetched issues, newest to oldest.
  jq -s -c --argjson k "$ISSUE_SAMPLE" '
    . as $all | ($all | length) as $n
    | if $n <= $k then $all else [range(0; $k) | $all[(. * $n / $k | floor)]] end
    | .[]' "$WORK/issues.jsonl" >"$WORK/sample.jsonl"
  n="$(wc -l <"$WORK/sample.jsonl" | tr -d ' ')"
  info "$KEY: sampling $n of $total issues (query: $q)" >&2

  : >"$WORK/records.jsonl"
  i=0
  while IFS= read -r issue; do
    i=$((i + 1))
    comments='[]'
    if [[ "$(jq '.comments' <<<"$issue")" -gt 0 ]]; then
      comments="$(gh api "repos/$REPO/issues/$(jq '.number' <<<"$issue")/comments?per_page=30" \
        --jq '[.[] | {created_at, login: .user.login, type: .user.type, assoc: .author_association}]')"
    fi
    jq -c --argjson c "$comments" '
      .author as $a
      | ([$c[] | select(.login != $a and .type != "Bot" and (.login | endswith("[bot]") | not))][0]) as $r
      | {number, created_at, state, author: $a,
         first_response_at: ($r.created_at // null), responder: ($r.login // null),
         responder_association: ($r.assoc // null)}' <<<"$issue" >>"$WORK/records.jsonl"
  done <"$WORK/sample.jsonl"

  jq -s -c --arg from "$SINCE_90D" --arg to "$NEWEST_ISSUE" --arg query "$q" --argjson total "$total" '
    def median: sort | if length == 0 then null
                       elif length % 2 == 1 then .[length / 2 | floor]
                       else (.[length / 2 - 1] + .[length / 2]) / 2 end;
    def r1: if . == null then null else (. * 10 | round) / 10 end;
    map(. + {hours_to_first_response:
        (if .first_response_at then ((.first_response_at | fromdateiso8601) - (.created_at | fromdateiso8601)) / 3600 | r1 else null end)}) as $s
    | ([$s[] | select(.hours_to_first_response != null)]) as $answered
    | ($answered | map(select(.responder_association | IN("OWNER", "MEMBER", "COLLABORATOR")))) as $by_maint
    | {
        window_from: $from, window_to: $to, search_query: $query,
        issues_in_window: $total,
        sampled: ($s | length),
        answered: ($answered | length),
        unanswered: (($s | length) - ($answered | length)),
        unanswered_but_closed: ([$s[] | select(.first_response_at == null and .state == "closed")] | length),
        answered_pct: (if ($s | length) > 0 then (($answered | length) * 1000 / ($s | length) | round) / 10 else null end),
        median_hours_to_first_response: ($answered | map(.hours_to_first_response) | median | r1),
        first_response_by_maintainer: ($by_maint | length),
        median_hours_when_maintainer_first: ($by_maint | map(.hours_to_first_response) | median | r1),
        note: "first response = first comment by someone other than the author, not a bot; median covers answered issues only",
        samples: $s
      }' "$WORK/records.jsonl"
}

info "$KEY: repository"
REPO_JSON="$(section collect_repo)"
info "$KEY: commits since $SINCE_6M"
COMMITS_JSON="$(section collect_commits)"
info "$KEY: releases and tags since $SINCE_12M"
RELEASES_JSON="$(section collect_releases)"
TAGS_JSON="$(section collect_tags)"
if [[ -n "$CRATE" ]]; then
  info "$KEY: crates.io ($CRATE)"
fi
CRATES_JSON="$(section collect_crates_io)"
info "$KEY: issue response times (about $ISSUE_SAMPLE API calls)"
ISSUES_JSON="$(section collect_issues)"

REMAINING_AFTER="$(core_remaining)"
SEARCH_REMAINING="$(gh api rate_limit --jq '.resources.search.remaining')"

SCOPE_NOTE="null"
if [[ "$KEY" == "gpui" ]]; then
  SCOPE_NOTE='"zed-industries/zed is a monorepo: stars, forks, license (NOASSERTION: mixed GPL/AGPL/Apache), pushed_at and releases/tags describe the Zed editor as a whole (tags include moving tags such as nightly and collab-production). Commits are restricted to crates/gpui, issues to the label area:gpui, and crates_io describes the gpui crate itself."'
fi

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-health.json"
jq -n \
  --arg key "$KEY" \
  --arg repo "$REPO" \
  --arg path "$REPO_PATH" \
  --arg timestamp "$(iso_now)" \
  --arg since6 "$SINCE_6M" --arg since12 "$SINCE_12M" --arg since90 "$SINCE_90D" \
  --argjson repo_info "$REPO_JSON" \
  --argjson commits "$COMMITS_JSON" \
  --argjson releases "$RELEASES_JSON" \
  --argjson tags "$TAGS_JSON" \
  --argjson crates "$CRATES_JSON" \
  --argjson issues "$ISSUES_JSON" \
  --argjson before "$REMAINING_BEFORE" --argjson after "$REMAINING_AFTER" \
  --argjson search_left "$SEARCH_REMAINING" \
  --argjson scope_note "$SCOPE_NOTE" \
  '{
    key: $key,
    repo: $repo,
    path_filter: (if $path == "" then null else $path end),
    collected_at: $timestamp,
    windows: {commits_since: $since6, releases_since: $since12, issues_since: $since90},
    scope_note: $scope_note,
    summary: {
      stars: ($repo_info.stars // null),
      license: ($crates.license // $repo_info.license_spdx // null),
      created_at: ($repo_info.created_at // null),
      pushed_at: ($repo_info.pushed_at // null),
      contributors_ge_10_commits_6m: ($commits.contributors_ge_10_commits // null),
      top_contributor_share_pct_6m: ($commits.top_contributor_share_pct // null),
      releases_last_12m: ($releases.releases_last_12m // null),
      tags_last_12m: ($tags.tags_last_12m // null),
      crates_io_versions_last_12m: ($crates.versions_last_12m // null),
      median_hours_to_first_response_90d: ($issues.median_hours_to_first_response // null),
      issues_answered_pct: ($issues.answered_pct // null)
    },
    repository: $repo_info,
    bus_factor: $commits,
    releases: $releases,
    tags: $tags,
    crates_io: $crates,
    issue_response: $issues,
    api_calls: {core_remaining_before: $before, core_remaining_after: $after,
                core_calls_used: (if $after <= $before then ($before - $after) else null end),
                search_remaining_after: $search_left}
  }' >"$OUT"

info "$KEY: $(jq -c '.summary' "$OUT")"
if [[ "$REMAINING_AFTER" -le "$REMAINING_BEFORE" ]]; then
  info "wrote $OUT (API calls used: $((REMAINING_BEFORE - REMAINING_AFTER)))"
else
  info "wrote $OUT (the hourly API quota reset during the run; call count unknown)"
fi
if jq -e '[.repository, .bus_factor, .releases, .tags, .crates_io, .issue_response] | any(. != null and type == "object" and has("error"))' "$OUT" >/dev/null; then
  warn "one or more sections failed; see the \"error\" fields in $OUT"
  exit 1
fi
