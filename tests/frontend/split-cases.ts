export const clipboardTables = [
  {
    source: 'Excel',
    text: '学号\t备注\r\n0012\t"第一行\n第二行"\r\n0012\t\r\n',
    html: `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head>
    <style>.xl65 {mso-number-format:"0000";}</style></head><body>
    <!--StartFragment--><table border=0 cellpadding=0 cellspacing=0 width=172 style='border-collapse:collapse;table-layout:fixed'>
    <tr height=18><td>学号</td><td>备注</td></tr>
    <tr><td class=xl65 x:num>12</td><td style='white-space:normal'>第一行<br
    style='mso-data-placement:same-cell'>第二行</td></tr>
    <tr><td class=xl65 x:num>12</td><td></td></tr>
    </table><!--EndFragment--></body></html>`,
    values: ['学号', '备注', '0012', '第一行\n第二行', '0012', ''],
    columns: 2,
  },
  {
    source: 'Excel single column',
    text: '0001\r\n0001\r\n',
    html: `<!--StartFragment--><table style="mso-displayed-decimal-separator:'.'"><tr><td class=xl65>1</td></tr><tr><td class=xl65>1</td></tr></table><!--EndFragment-->`,
    values: ['0001', '0001'],
    columns: 1,
  },
  {
    source: 'WPS',
    text: '编号\t说明\r\n0008\t"他说""好""\t下一项"\r\n',
    html: `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><meta name=Generator content="WPS Office"></head>
    <body><!--StartFragment--><table border=0 cellspacing=0 cellpadding=0 style="border-collapse:collapse">
    <tr><td class="et1">编号</td><td class="et1">说明</td></tr>
    <tr><td class="et2" x:str>0008</td><td class="et1" x:str>他说&quot;好&quot; 下一项</td></tr></table><!--EndFragment--></body></html>`,
    values: ['编号', '说明', '0008', '他说"好"\t下一项'],
    columns: 2,
  },
  {
    source: 'Google Sheets',
    text: '001\t"red\nblue"\n001\t',
    html: `<meta charset="utf-8"><google-sheets-html-origin><table xmlns="http://www.w3.org/1999/xhtml" dir="ltr" cellspacing="0" cellpadding="0">
    <colgroup><col width="100"/><col width="100"/></colgroup><tbody>
    <tr><td data-sheets-value='{"1":2,"2":"001"}'>001</td><td data-sheets-value='{"1":2,"2":"red&#10;blue"}'>red<br>blue</td></tr>
    <tr><td data-sheets-value='{"1":2,"2":"001"}'>001</td><td></td></tr></tbody></table></google-sheets-html-origin>`,
    values: ['001', 'red\nblue', '001', ''],
    columns: 2,
  },
  {
    source: 'Chrome',
    text: 'Name\tNotes\nA\tred\nblue\nmore here\nend\none two',
    html: `<meta charset="utf-8"><table style="border-collapse: collapse;">
    <thead><tr><th>Name</th><th>Notes</th></tr></thead>
    <tbody><tr><td rowspan="2">A</td><td>red<br>blue<div>more
        here</div><img src="/never-fetch"><script>throw Error()</script></td></tr>
    <tr><td>end</td></tr><tr><td colspan="2">one&nbsp;two</td></tr></tbody></table>`,
    values: ['Name', 'Notes', 'A', 'red\nblue\nmore here', '', 'end', 'one two', ''],
    columns: 2,
  },
];
