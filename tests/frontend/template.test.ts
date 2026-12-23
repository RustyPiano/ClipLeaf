import { expect, test } from 'bun:test';
import {
  parseTemplate,
  templateValues,
  fillTemplate,
  templateFits,
} from '../../src/lib/utils/template';

test('template names use Unicode characters, trim spaces and reuse exact names', () => {
  const text = 'Hello {{ 姓名 }} / {{a_1-e\u0301 中}} / {{姓名}} / {{__proto__}}';
  const template = parseTemplate(text)!;
  expect(template.fields.map((field) => field.name)).toEqual([
    '姓名',
    'a_1-e\u0301 中',
    '__proto__',
  ]);
  expect(template.parts.map((part) => part.text).join('')).toBe(text);
  expect(fillTemplate(template, ['{{date}}', '', '$&'])).toBe('Hello {{date}} /  / {{date}} / $&');
  expect(parseTemplate('{{  ' + '𠀀'.repeat(40) + ' }}')).not.toBeNull();
  expect(parseTemplate('{{' + '𠀀'.repeat(41) + '}}')).toBeNull();
});

test('empty, malformed and code expressions stay literal', () => {
  const literal =
    '{{}} {{   }} {name} {{{name}}} {{ user.name }} {{ list | join }} {{#if}} {{a\nb}} {{\tname}} {{!}}';
  expect(parseTemplate(literal)).toBeNull();
  expect(fillTemplate(parseTemplate(literal + '{{valid}}')!, ['yes'])).toBe(literal + 'yes');
});

test('automatic fields follow the placeholder language, with local dates and empty clipboard', () => {
  const template = parseTemplate(
    '{{日期}} {{dAtE}} {{剪贴板}} {{CLIPBOARD}} {{clipboard}} {{date}} {{name}}'
  )!;
  const today = new Date(2026, 11, 17);
  const dates = ['2026年12月17日', 'December 17, 2026'];
  expect(templateValues(template, 'abc', today)).toEqual([...dates, 'abc', 'abc', '']);
  expect(templateValues(template, '', today)).toEqual([...dates, '', '', '']);
});

test('template size counts every occurrence in UTF-8 before expanding the clipboard', () => {
  const repeated = parseTemplate('{{clipboard}}'.repeat(1000))!;
  expect(templateFits(repeated, ['a'.repeat(50000)])).toBe(true);
  expect(templateFits(repeated, ['字'.repeat(20000)])).toBe(false);
});
