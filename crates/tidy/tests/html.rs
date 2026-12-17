use tidy::embed::Verbatim;
use tidy::html::{Options, format};

fn html(text: &str) -> String {
  let options = Options { filepath: Some("index.html".into()), ..Options::default() };
  format(text, &options, &mut Verbatim).unwrap()
}

#[test]
fn formats_a_document() {
  assert_eq!(
    html(
      "<!DOCTYPE html><html><head><title>Hi</title></head><body><p class='a   b'>Hello <b>world</b></p></body></html>"
    ),
    "<!doctype html>\n<html>\n  <head>\n    <title>Hi</title>\n  </head>\n  <body>\n    <p class=\"a b\">Hello <b>world</b></p>\n  </body>\n</html>\n"
  );
}

#[test]
fn prints_attributes() {
  assert_eq!(
    html(
      "<div class=\"a  b\" id = \"x\" data-a='y' data-b=\"it&apos;s\" title=\"one\ntwo\" CLASS=\"c\" class=\" d\" Data-X=\"z\" onclick=\"go()\" style=\"color:red\" class=\"e\tf\" xlink:href=\"#q\"><svg viewBox=\"0 0 1 1\"></svg></div>\n"
    ),
    "<div\n  class=\"a b\"\n  id=\"x\"\n  data-a=\"y\"\n  data-b=\"it's\"\n  title=\"one\ntwo\"\n  class=\"c\"\n  class=\"d\"\n  Data-X=\"z\"\n  onclick=\"go()\"\n  style=\"color: red\"\n  class=\"e f\"\n  xlink:href=\"#q\"\n>\n  <svg viewBox=\"0 0 1 1\"></svg>\n</div>\n"
  );
}

#[test]
fn prints_quotes_and_entities() {
  assert_eq!(
    html(
      "<div data-a='{\"x\":1}' data-b='plain' data-c=\"a &amp; b\" data-d=\"say &quot;hi&quot;\" data-e='it&apos;s \"x\"' style=\"color:red\" onclick=\"go()\" title='\"q\" and &quot;r&quot;'><img srcset=\"a.png 1x, b.png 2x\"></div>\n"
    ),
    "<div\n  data-a='{\"x\":1}'\n  data-b=\"plain\"\n  data-c=\"a &amp; b\"\n  data-d='say \"hi\"'\n  data-e='it&apos;s \"x\"'\n  style=\"color: red\"\n  onclick=\"go()\"\n  title='\"q\" and \"r\"'\n>\n  <img srcset=\"a.png 1x, b.png 2x\" />\n</div>\n"
  );
}

#[test]
fn escapes_double_quotes_that_a_style_attribute_gains() {
  assert_eq!(
    html("<p style=\"font-family: 'Helvetica'\">x</p>\n"),
    "<p style=\"font-family: &quot;Helvetica&quot;\">x</p>\n"
  );
  assert_eq!(
    html(
      "<p style=\"font-family:'Helvetica'; font-size:16px; line-height:26px; font-weight:700; text-align:center; padding-top:24px\">x</p>\n"
    ),
    "<p\n  style=\"\n    font-family: &quot;Helvetica&quot;;\n    font-size: 16px;\n    line-height: 26px;\n    font-weight: 700;\n    text-align: center;\n    padding-top: 24px;\n  \"\n>\n  x\n</p>\n"
  );
}

#[test]
fn prints_borrowed_markers_once() {
  assert_eq!(html("<b>a</b><textarea> </textarea>"), "<b>a</b><textarea> </textarea>\n");
  assert_eq!(html("<p><br><textarea> </textarea></p>"), "<p><br /><textarea> </textarea></p>\n");
  assert_eq!(
    html("<b>a</b><textarea> </textarea><b>c</b>"),
    "<b>a</b><textarea> </textarea><b>c</b>\n"
  );
}

#[test]
fn leaves_attributes_without_embedded_formatting() {
  let options = Options { format_embedded: false, ..Options::default() };
  assert_eq!(
    format(
      "<img class=\"a   b\" srcset=\"a.png 1x,b.png   2x\"><p style=\"color:red\"></p>",
      &options,
      &mut Verbatim
    )
    .unwrap(),
    "<img class=\"a   b\" srcset=\"a.png 1x,b.png   2x\" />\n<p style=\"color:red\"></p>\n"
  );
}

#[test]
fn takes_another_ignore_directive() {
  let options = Options { ignore: "tidy-ignore".into(), ..Options::default() };
  let text = "<!-- tidy-ignore -->\n<p   a=b>x</p>\n<!-- tidy-ignore-attribute -->\n<p   a=b>x</p>\n<!-- prettier-ignore -->\n<p   a=b>x</p>\n";
  assert_eq!(
    format(text, &options, &mut Verbatim).unwrap(),
    "<!-- tidy-ignore -->\n<p   a=b>x</p>\n<!-- tidy-ignore-attribute -->\n<p a=b>x</p>\n<!-- prettier-ignore -->\n<p a=\"b\">x</p>\n"
  );
}

#[test]
fn tells_the_host_whether_a_script_is_a_module() {
  let mut modules = Vec::new();
  let mut hook = |request: tidy::embed::Request<'_>| {
    modules.push(request.module);
    Some("x = `</SCRIPT>`".to_owned())
  };
  let text = "<script>a</script>\n<script type=\"module\">a</script>\n<script type=\"text/babel\" data-type=\"module\">a</script>\n";
  let printed = format(text, &Options::default(), &mut hook).unwrap();
  assert_eq!(modules, [false, true, true]);
  assert_eq!(printed.matches(r"x = `<\/SCRIPT>`").count(), 3, "{printed}");
}

#[test]
fn formats_mjml_by_name() {
  assert_eq!(tidy::Language::file("mail.mjml"), Some(tidy::Language::Mjml));
  let text = "<mjml><mj-head><mj-style>.a{color:red}</mj-style></mj-head><mj-body><mj-text>Hi</mj-text></mj-body></mjml>\n";
  let expected = "<mjml\n  ><mj-head\n    ><mj-style>\n      .a {\n        color: red;\n      }\n    </mj-style></mj-head\n  ><mj-body><mj-text>Hi</mj-text></mj-body></mjml\n>\n";
  let options = tidy::Options::default();
  let formatted = tidy::Formatter::default()
    .format(text, tidy::Language::Mjml, &options, Some("mail.mjml"), &mut Verbatim)
    .unwrap()
    .to_owned();
  assert_eq!(formatted, expected);
}

#[test]
fn keeps_whitespace_in_svg_text_under_xml_space_preserve() {
  let cases = [
    (
      "<svg><text xml:space=\"preserve\">two  spaces</text></svg>\n",
      "<svg><text xml:space=\"preserve\">two  spaces</text></svg>\n",
    ),
    (
      "<svg xml:space=\"preserve\"><g><path d=\"M0 0\"/><path d=\"M1 1\"/></g><text x=\"0\">a  <tspan>b  c</tspan>  d</text></svg>\n",
      "<svg xml:space=\"preserve\">\n  <g>\n    <path d=\"M0 0\" />\n    <path d=\"M1 1\" />\n  </g>\n  <text x=\"0\">a  <tspan>b  c</tspan>  d</text>\n</svg>\n",
    ),
    (
      "<svg><text xml:space=\"preserve\">\n  line  one\n  <tspan>two</tspan>\n</text></svg>\n",
      "<svg>\n  <text xml:space=\"preserve\">\n  line  one\n  <tspan>two</tspan>\n</text>\n</svg>\n",
    ),
    (
      "<svg><text>a  <tspan xml:space=\"preserve\">b  c</tspan>  d</text></svg>\n",
      "<svg>\n  <text>a <tspan xml:space=\"preserve\">b  c</tspan> d</text>\n</svg>\n",
    ),
    (
      "<svg xml:space=\"preserve\"><text xml:space=\"default\">a  b</text></svg>\n",
      "<svg xml:space=\"preserve\"><text xml:space=\"default\">a  b</text></svg>\n",
    ),
    (
      "<svg><g xml:space=\"preserve\"><text>a  b</text></g><text>c  d</text></svg>\n",
      "<svg>\n  <g xml:space=\"preserve\"><text>a  b</text></g>\n  <text>c d</text>\n</svg>\n",
    ),
    (
      "<div xml:space=\"preserve\"><svg><text>a  b</text></svg></div>\n",
      "<div xml:space=\"preserve\">\n  <svg><text>a b</text></svg>\n</div>\n",
    ),
    (
      "<p><text xml:space=\"preserve\">a  b</text></p>\n",
      "<p><text xml:space=\"preserve\">a b</text></p>\n",
    ),
    (
      "<svg xml:space=\"preserve\"><text> </text></svg>\n",
      "<svg xml:space=\"preserve\"><text> </text></svg>\n",
    ),
    ("<svg><text>two  spaces</text></svg>\n", "<svg><text>two spaces</text></svg>\n"),
    (
      "<svg><text x=\"0\">a  <tspan>b  c</tspan>  d</text><text>e\n\n  f</text></svg>\n",
      "<svg>\n  <text x=\"0\">a <tspan>b c</tspan> d</text>\n  <text>e f</text>\n</svg>\n",
    ),
    (
      "<svg><text xml:space=\"preserve\">a  <tspan/></text></svg>\n",
      "<svg>\n  <text xml:space=\"preserve\">a  <tspan/></text>\n</svg>\n",
    ),
    (
      "<svg><text xml:space=\"preserve\" x=\"10\" y=\"20\" font-family=\"monospace\" font-size=\"12\">long long long long long long  long</text></svg>\n",
      "<svg>\n  <text\n    xml:space=\"preserve\"\n    x=\"10\"\n    y=\"20\"\n    font-family=\"monospace\"\n    font-size=\"12\"\n  >long long long long long long  long</text>\n</svg>\n",
    ),
    ("<div xml:space=\"preserve\">a  b</div>\n", "<div xml:space=\"preserve\">a b</div>\n"),
  ];
  for (input, expected) in cases {
    assert_eq!(html(input), expected, "{input}");
  }
}

#[test]
fn formats_styles_with_the_style_sheet_options() {
  let mut options = tidy::Options::default();
  options.share(&tidy::Shared { single_quote: Some(true), ..Default::default() });
  let text = "<style>\na { b: \"c\" }\n</style>\n";
  assert_eq!(
    tidy::format(text, tidy::Language::Html, &options, None, &mut Verbatim).unwrap(),
    "<style>\n  a {\n    b: 'c';\n  }\n</style>\n"
  );
}
