use tidy::embed::Verbatim;
use tidy::handlebars::{Dialect, Options, format};

fn hbs(text: &str) -> String {
  format(text, &Options::default(), &mut Verbatim).unwrap()
}

#[test]
fn formats_a_template() {
  assert_eq!(
    hbs(
      "<div   class=\"a  b\">\n{{#if   foo}}\n<p>{{bar baz=1   qux=\"x\"}}</p>\n{{else}}\n  nope\n{{/if}}</div>\n"
    ),
    "<div class=\"a b\">\n  {{#if foo}}\n    <p>{{bar baz=1 qux=\"x\"}}</p>\n  {{else}}\n    nope\n  {{/if}}</div>"
  );
}

fn with(text: &str, options: Options) -> String {
  format(text, &options, &mut Verbatim).unwrap()
}

#[test]
fn formats_tempura() {
  assert_eq!(
    hbs(
      "{{#expect  items,\n  title }}\n{{#var count=items.length;}}\n<ul>\n{{#each items as item,i}}\n<li{{#if item.done}} class=\"done\"{{/if}}>{{item.text}}</li>\n{{/each}}\n</ul>\n{{#if count == 0}}\n<p>Done</p>\n{{#elif count > 9}}\n<p>{{{ count }}} left</p>\n{{#else}}\n{{#partial   src=\"nav\"  }}\n{{/if}}\n"
    ),
    "{{#expect items, title}}\n{{#var count = items.length}}\n<ul>\n  {{#each items as item, i}}\n    <li {{#if item.done}} class=\"done\"{{/if}}>{{ item.text }}</li>\n  {{/each}}\n</ul>\n{{#if count == 0}}\n  <p>Done</p>\n{{#elif count > 9}}\n  <p>{{{ count }}} left</p>\n{{#else}}\n  {{#partial src=\"nav\"}}\n{{/if}}"
  );
}

#[test]
fn keeps_the_text_of_other_languages() {
  let options = Options { filepath: Some("robots.txt.hbs".into()), ..Options::default() };
  assert_eq!(
    with(
      "User-agent: *\n      {{#if   live}}\nAllow: /\n   {{#else}}\nDisallow: /\n{{/if}}\nSitemap: {{$site.url}}sitemap.xml\n",
      options
    ),
    "User-agent: *\n{{#if live}}\nAllow: /\n{{#else}}\nDisallow: /\n{{/if}}\nSitemap: {{ $site.url }}sitemap.xml\n"
  );
}

#[test]
fn spaces_values_in_tempura_only() {
  let handlebars = Options { dialect: Dialect::Handlebars, ..Options::default() };
  let tempura = Options { dialect: Dialect::Tempura, ..Options::default() };
  assert_eq!(with("<p>{{ name }}</p>", handlebars), "<p>{{name}}</p>");
  assert_eq!(with("<p>{{name}}</p>", tempura), "<p>{{ name }}</p>");
  assert_eq!(hbs("<p>{{name}}</p>"), "<p>{{name}}</p>");
}

#[test]
fn keeps_tempura_comments_as_written() {
  let tempura = Options { dialect: Dialect::Tempura, ..Options::default() };
  assert_eq!(
    with("{{!-- todo --}}\n{{!\n  many\n  lines\n!}}\n<p>{{x}}</p>", tempura),
    "{{!-- todo --}}\n{{!\n  many\n  lines\n!}}\n<p>{{ x }}</p>"
  );
}

#[test]
fn takes_another_ignore_directive() {
  let options = Options { ignore: "tidy-ignore".into(), ..Options::default() };
  let text = "{{! tidy-ignore }}\n<p   a=\"b\">x</p>\n{{! prettier-ignore }}\n<p   a=\"b\">x</p>\n";
  assert_eq!(
    format(text, &options, &mut Verbatim).unwrap(),
    "{{! tidy-ignore }}\n<p   a=\"b\">x</p>\n{{! prettier-ignore }}\n<p a=\"b\">x</p>"
  );
}

fn tempura(text: &str) -> String {
  with(text, Options { dialect: Dialect::Tempura, ..Options::default() })
}

#[test]
fn breaks_attributes_before_values() {
  assert_eq!(
    tempura(
      "{{#if a}}\n<ul>\n\t{{#each findings as finding}}\n\t<li>\n\t\t<span class=\"sev sev-{{ finding.severity }}\">{{ finding.severity }}</span>\n\t</li>\n\t{{/each}}\n</ul>\n{{/if}}\n"
    ),
    "{{#if a}}\n  <ul>\n    {{#each findings as finding}}\n      <li>\n        <span\n          class=\"sev sev-{{ finding.severity }}\"\n        >{{ finding.severity }}</span>\n      </li>\n    {{/each}}\n  </ul>\n{{/if}}"
  );
}

#[test]
#[cfg(feature = "js")]
fn breaks_a_long_value_once() {
  assert_eq!(
    tempura(
      "<div>\n<p>{{ items.filter((item) => item.done && item.visible && !item.archived).map((item) => item.title).join(\", \") }}</p>\n</div>\n"
    ),
    "<div>\n  <p>{{\n    items\n      .filter((item) => item.done && item.visible && !item.archived)\n      .map((item) => item.title)\n      .join(\", \")\n  }}</p>\n</div>"
  );
}

#[test]
#[cfg(feature = "js")]
fn breaks_values_in_attributes_last() {
  assert_eq!(
    tempura(
      "{{#each projects as project}}\n{{#each project.findings as finding}}\n{{#if finding.open}}\n<li>\n<a class=\"finding\" href=\"/projects/{{ project.id }}/findings/{{ finding.id }}?tab=details\">{{ finding.title }}</a>\n<a href=\"/x/{{ items.filter((item) => item.done && !item.archived).length }}/y\">x</a>\n</li>\n{{/if}}\n{{/each}}\n{{/each}}\n"
    ),
    "{{#each projects as project}}\n  {{#each project.findings as finding}}\n    {{#if finding.open}}\n      <li>\n        <a\n          class=\"finding\"\n          href=\"/projects/{{ project.id }}/findings/{{ finding.id }}?tab=details\"\n        >{{ finding.title }}</a>\n        <a\n          href=\"/x/{{\n            items.filter((item) => item.done && !item.archived).length\n          }}/y\"\n        >x</a>\n      </li>\n    {{/if}}\n  {{/each}}\n{{/each}}"
  );
}

#[test]
#[cfg(feature = "js")]
fn fits_values_inside_their_braces() {
  assert_eq!(
    tempura(
      "{{#if user}}\n{{#each user.projects as project}}\n{{#if project.visible}}\n{{#each project.findings as finding}}\n<li>\n<p>{{ formatDate(finding.createdAt, { month: \"short\", day: \"numeric\", y: 1 }) }}</p>\n<p>{{ formatDate(finding.createdAt, { month: \"short\", day: \"numeric\" }) }}</p>\n<p>{{{ renderMarkdown(finding.description, { sanitize: true, inline: true }) }}}</p>\n</li>\n{{/each}}\n{{/if}}\n{{/each}}\n{{/if}}\n"
    ),
    "{{#if user}}\n  {{#each user.projects as project}}\n    {{#if project.visible}}\n      {{#each project.findings as finding}}\n        <li>\n          <p>{{\n            formatDate(finding.createdAt, {\n              month: \"short\",\n              day: \"numeric\",\n              y: 1,\n            })\n          }}</p>\n          <p>{{\n            formatDate(finding.createdAt, { month: \"short\", day: \"numeric\" })\n          }}</p>\n          <p>{{{\n            renderMarkdown(finding.description, {\n              sanitize: true,\n              inline: true,\n            })\n          }}}</p>\n        </li>\n      {{/each}}\n    {{/if}}\n  {{/each}}\n{{/if}}"
  );
}

#[test]
fn lays_out_svg_as_html_does() {
  let cases = [
    (
      "<button><svg viewBox=\"0 0 24 24\"><circle r=\"6\" /><path d=\"m1 1\" /></svg> <span>Search</span></button>",
      "<button><svg viewBox=\"0 0 24 24\">\n    <circle r=\"6\" />\n    <path d=\"m1 1\" />\n  </svg>\n  <span>Search</span></button>",
    ),
    ("<svg><circle/></svg>", "<svg><circle /></svg>"),
    (
      "<svg class=\"moon\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" aria-hidden=\"true\"><path d=\"M20 14.5A8 8 0 0 1 9.5 4\" /></svg>",
      "<svg\n  class=\"moon\"\n  viewBox=\"0 0 24 24\"\n  fill=\"none\"\n  stroke=\"currentColor\"\n  aria-hidden=\"true\"\n>\n  <path d=\"M20 14.5A8 8 0 0 1 9.5 4\" />\n</svg>",
    ),
    ("<svg><g><circle/></g></svg>", "<svg>\n  <g><circle /></g>\n</svg>"),
    (
      "<svg><title>Icon  name</title><text x=\"0\">a<tspan>b</tspan> {{name}}</text></svg>",
      "<svg>\n  <title>Icon name</title>\n  <text x=\"0\">a<tspan>b</tspan> {{name}}</text>\n</svg>",
    ),
    (
      "<svg><foreignObject><span>hi</span><b>x</b></foreignObject></svg>",
      "<svg>\n  <foreignObject><span>hi</span><b>x</b></foreignObject>\n</svg>",
    ),
    ("<svg>\n<circle/>\n\n\n<path/>\n</svg>", "<svg>\n  <circle />\n\n  <path />\n</svg>"),
    (
      "<svg>{{#if a}}<rect/>{{else}}<circle/><path/>{{/if}}</svg>",
      "<svg>\n  {{#if a}}\n    <rect />\n  {{else}}\n    <circle />\n    <path />\n  {{/if}}\n</svg>",
    ),
    (
      "<svg><g>{{#if a}}  x  {{/if}}<path/></g></svg>",
      "<svg>\n  <g>{{#if a}} x {{/if}}<path /></g>\n</svg>",
    ),
    (
      "<svg>{{#if a}}<rect/>{{else}}{{/if}}</svg>",
      "<svg>\n  {{#if a}}\n    <rect />\n  {{else}}\n  {{/if}}\n</svg>",
    ),
    (
      "<svg>{{! prettier-ignore }}\n<g   ><circle/></g><path/></svg>",
      "<svg>\n  {{! prettier-ignore }}\n  <g   ><circle/></g>\n  <path />\n</svg>",
    ),
  ];
  for (input, expected) in cases {
    assert_eq!(hbs(input), expected, "{input}");
    assert_eq!(hbs(expected), expected, "{expected}");
  }
}
