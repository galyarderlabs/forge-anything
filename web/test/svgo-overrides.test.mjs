import { test } from "node:test";
import assert from "node:assert/strict";
import { optimize } from "svgo";

// Regression guard for the domutils/css-what security overrides in
// package.json: css-select 6 (via astro > svgo) declares domutils ^3.2.2
// and css-what ^7.0.0, but the overrides force the patched majors
// (domutils 4.1.2, css-what 8.1.0). Exercise selector-heavy paths —
// attribute, class, namespace, and structural selectors — so API drift
// in the forced majors fails here instead of in the site build.
const SVG = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
  <!-- comment -->
  <g data-x="1" class="a b">
    <rect width="10" height="10" fill="#ff0000"/>
    <use xlink:href="#p"/>
  </g>
  <path id="p" d="M0 0L10 10"/>
</svg>`;

test("svgo optimize survives the forced domutils/css-what majors", () => {
  const { data } = optimize(SVG, {
    plugins: ["preset-default", { name: "removeAttrs", params: { attrs: "(data-x)" } }],
  });
  assert.ok(!data.includes("data-x"), data);
  assert.ok(!data.includes("<!--"), data);
  assert.match(data, /<svg[^>]*xmlns:xlink=/);
  assert.match(data, /xlink:href="#\w+"/);
});

test("attribute and structural selectors still match", () => {
  const { data } = optimize(SVG, {
    plugins: [{ name: "removeAttrs", params: { attrs: ["class"] } }],
  });
  assert.ok(!data.includes('class="a b"'), data);
  assert.ok(data.includes('data-x="1"'), data);
});
