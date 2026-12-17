# html

HTML pages from templates, with safe escaping: `use html`.

| Call | Result |
|---|---|
| `html.escape(s)` | s with `& < > " '` as `&amp; &lt; &gt; &quot; &#39;` |
| `html.render(template, data)` | the template filled from `data: {str: str}`: `str!` |

In a template:

| Write | Gives |
|---|---|
| `{{name}}` | the value of name, escaped: safe in text and in quoted attributes |
| `{{{name}}}` | the value as it is, for HTML that the program made, such as other rendered parts |
| `{{#name}}...{{/name}}` | the part only when the value is not `""` |
| `{{^name}}...{{/name}}` | the part only when the value is `""` |

Spaces inside the braces are allowed: `{{ name }}`. A name that is not in data is an error, so typos show.
In a string literal of the program each brace is written twice, as `"{{{{name}}}}"`, because `{x}` puts a
value into a string; a template read from a file is written as above. There are no loops: render each item, join them, and insert the result with `{{{ }}}`.
Escaping covers HTML text and attribute values in quotes; values inside `<script>`, `<style>`, URLs in `href`
or unquoted attributes need their own checks.

```
use html

fn main() {
    let item = "<li>{{{{name}}}}{{{{#new}}}} <b>new</b>{{{{/new}}}}</li>"
    var rows: [str] = []
    for name in ["tea", "<jam>"] {
        push(rows, html.render(item, {"name": name, "new": ""})?)
    }
    let page = "<h1>{{{{title}}}}</h1><ul>{{{{{{items}}}}}}</ul>"
    print(html.render(page, {"title": "Tom & Jerry", "items": join(rows, "")})?)
    // <h1>Tom &amp; Jerry</h1><ul><li>tea</li><li>&lt;jam&gt;</li></ul>
}
```
