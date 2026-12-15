// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::*;
use pretty_assertions::assert_eq;

const PROFILE: RewriteProfile = RewriteProfile::new("SOURCE.md", &["source agent"])
    .with_case_sensitive_term_variants(&["Source"]);

#[test]
fn rewrites_terms_only_at_word_boundaries() {
    assert_eq!(
        PROFILE.rewrite("SOURCE.md Source source agent source_agent Source: café ‘Source’"),
        "AGENTS.md PolyAct PolyAct source_agent PolyAct: café ‘PolyAct’"
    );
}

#[test]
fn preserves_urls_and_emails_while_rewriting_surrounding_text() {
    assert_eq!(
        PROFILE.rewrite(
            r#"Source: https://Source.example/SOURCE.md?product=Source#Source
[Source](HTTPS://Source.example/a_(Source)/source.md "Source")Source
<http://Source.example/SOURCE.md>，Source
“https://Source.example/é/SOURCE.md” Source
`file:///Source/SOURCE.md` Source://Source/SOURCE.md
[Source](mailto:Source@example.com) [SOURCE.md](./SOURCE.md)
WWW.Source.example/SOURCE.md Source
https://Source.example/it's/SOURCE.md Source
<Source@example.com> Source@example.com support@Source.example Source
[Source](/Source/reference) [SOURCE.md](./Source/SOURCE.md)
SOURCE.md?section=details
[Source](#Source)
<a id="Source"></a>
![Source](https://example.com/Source/SOURCE.md "Source")
[![logo][SOURCE.md logo]](https://Source.example/Source)

[SOURCE.md logo]: ./logo.svg

| URL | Agent | Instructions |
| --- | --- | --- |
|https://example.com|Source|[docs](SOURCE.md)|

[Source][Source] [Source][] [Source]

[Source]: https://example.com/Source/SOURCE.md "Source"
"#,
        ),
        r#"PolyAct: https://Source.example/SOURCE.md?product=Source#Source
[PolyAct](HTTPS://Source.example/a_(Source)/source.md "PolyAct")PolyAct
<http://Source.example/SOURCE.md>，PolyAct
“https://Source.example/é/SOURCE.md” PolyAct
`file:///Source/SOURCE.md` Source://Source/SOURCE.md
[PolyAct](mailto:Source@example.com) [AGENTS.md](./AGENTS.md)
WWW.Source.example/SOURCE.md PolyAct
https://Source.example/it's/SOURCE.md PolyAct
<Source@example.com> Source@example.com support@Source.example PolyAct
[PolyAct](/PolyAct/reference) [AGENTS.md](./PolyAct/AGENTS.md)
AGENTS.md?section=details
[PolyAct](#PolyAct)
<a id="PolyAct"></a>
![PolyAct](https://example.com/Source/SOURCE.md "PolyAct")
[![logo][AGENTS.md logo]](https://Source.example/Source)

[AGENTS.md logo]: ./logo.svg

| URL | Agent | Instructions |
| --- | --- | --- |
|https://example.com|Codex|[docs](AGENTS.md)|

[PolyAct][PolyAct] [PolyAct][] [PolyAct]

[PolyAct]: https://example.com/Source/SOURCE.md "PolyAct"
"#
    );
}
