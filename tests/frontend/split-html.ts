import { expect, type Page } from '@playwright/test';
import { clipboardTables } from './split-cases';
import type { Content } from '../../src/lib/split/model';

export async function checkHtmlTables(page: Page) {
  const inputs = [
    ...clipboardTables,
    {
      source: 'one cell',
      text: 'A\tB',
      html: '<table><tr><td>A B</td></tr></table>',
      columns: 0,
      values: [],
    },
    {
      source: 'multiple tables',
      text: 'x\ty',
      html: '<table><tr><td>1</td></tr></table><table><tr><td>2</td></tr></table>',
      columns: 1,
      values: ['1', '2'],
    },
    {
      source: 'merged cells',
      text: 'a\ta\nb\tc',
      html: '<table><tr><td colspan="2">a</td></tr><tr><td>b</td><td>c</td></tr></table>',
      columns: 2,
      values: ['a', '', 'b', 'c'],
    },
    {
      source: 'source wrapping',
      text: 'one\ntwo\nthree',
      html: '<table><tr><td>  one\n  <span> two</span><p>three</p></td><td> A&nbsp;&nbsp;B </td></tr></table>',
      columns: 2,
      values: ['one two\nthree', 'A  B'],
    },
  ];
  const results = await page.evaluate(async (inputs) => {
    const path = '/src/lib/split/model.ts';
    const { splitContent } = await import(path);
    return inputs.map(({ text, html }) => {
      const content: Content = splitContent(text, html);
      return {
        columns: content.columns,
        values: content.cells.map(({ start, end }) => content.text.slice(start, end)),
      };
    });
  }, inputs);
  for (const [i, { source, columns, values }] of inputs.entries())
    expect(results[i], source).toEqual({ columns, values });
}
