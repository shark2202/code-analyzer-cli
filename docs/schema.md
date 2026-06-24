# JSON Output Schemas

All JSON-producing commands include:

```json
{
  "schema_version": "1.0"
}
```

The schema version is a CLI output contract marker. Additive fields may appear within the same major version. Breaking shape changes require a new major version.

## Pagination

List-style JSON commands include a shared `pagination` object. This currently applies to `symbols`, `definitions`, `references`, and `call-graph`.

```json
{
  "pagination": {
    "offset": 0,
    "limit": 50,
    "returned": 50,
    "total": 120,
    "has_more": true,
    "next_offset": 50
  }
}
```

Use `--offset <next_offset>` with the same query to fetch the next page. `next_offset` is omitted when `has_more` is `false`.

## Commands

- `analyze`: full or limited structural analysis.
- `symbols`, `definitions`, `references`: query result wrappers.
- `call-graph`: call graph traversal.
- `graph --format json`: graph nodes and edges.
- `impact`: blast-radius analysis.
- `map`: codebase orientation map.
- `resolve`: best-effort call-edge resolution.
- `review`: diff/change review summary.
- `context`: query-oriented reading recommendations.

## Schema Files

- `schemas/impact.schema.json`
- `schemas/review.schema.json`
- `schemas/resolve.schema.json`

These schemas intentionally validate the stable top-level contract and key sections rather than every nested field. The CLI may add optional fields while preserving `schema_version`.
