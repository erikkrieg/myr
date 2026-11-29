local source = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
local root = vim.env.MYR_NVIM_RUNTIME or source
vim.opt.runtimepath:prepend(root)
vim.cmd('filetype on')
vim.cmd('syntax enable')

local checks = 0
local function equal(actual, expected, message)
  assert(actual == expected, ('%s: expected %s, got %s'):format(message, expected, actual))
  checks = checks + 1
end
local function token(line, text, group, offset)
  local content = vim.api.nvim_buf_get_lines(0, line - 1, line, false)[1]
  local column = assert(content:find(text, 1, true), text) + (offset or 0)
  equal(vim.fn.synIDattr(vim.fn.synID(line, column, 1), 'name'), group, ('line %d, %s'):format(line, text))
end
local function open(path)
  vim.cmd('edit! ' .. vim.fn.fnameescape(path))
  equal(vim.bo.filetype, 'myr', path .. ' filetype')
  equal(vim.b.current_syntax, 'myr', path .. ' syntax')
end

open(source .. '/tests/example.myr')
token(1, 'Synthetic', 'myrComment')
token(2, 'pane', 'myrDeclaration')
token(2, 'declaration context', 'myrNameComment')
token(2, 'café', 'myrQuotedName')
token(3, 'title', 'json5Key')
token(3, 'screen', 'json5String')
token(3, '}', 'json5String')
token(4, 'custom-key', 'json5Key')
token(4, '[', 'myrDelimiter')
token(4, 'true', 'json5Boolean')
token(4, 'false', 'json5Boolean')
token(4, 'null', 'json5Null')
for _, number in ipairs({'0x2A', '+Infinity', '-NaN', '.5', '2.e3'}) do
  token(4, number, 'json5Number')
end
token(5, 'nested', 'json5Key')
token(5, 'endpoint', 'json5Key')
token(5, '/*}', 'json5String')
token(5, 'note', 'json5Key')
token(5, '} ]', 'json5String')
for _, escape in ipairs({'\\x41', '\\u00E9', '\\0'}) do token(6, escape, 'json5Escape') end
token(7, 'first', 'json5String')
token(8, 'second', 'json5String')
token(9, 'screen', 'json5Comment')
token(11, 'pane', 'myrDeclaration')
token(11, 'account/history', 'myrName')
token(12, 'notes', 'myrName')
token(12, 'no whitespace', 'myrComment')
token(12, 'title', 'json5Key')
token(13, 'screen', 'myrDeclaration')
token(13, 'Overview', 'myrQuotedName')
token(13, 'border', 'json5Key')
token(14, 'café', 'myrReference')
token(14, 'two words', 'myrQuotedReference')
token(14, 'empty', 'myrEmpty')
token(15, 'account/history', 'myrReference')
token(15, "'empty'", 'myrEmpty')
for _, dimension in ipairs({'cols', 'rows'}) do token(16, dimension, 'myrDimension') end
for _, operator in ipairs({'<=', '&&', '>', '||', '>='}) do token(16, operator, 'myrOperator') end
token(16, '100', 'myrBound')
token(16, '(', 'myrDelimiter')
token(18, 'empty', 'myrEmpty')
token(20, 'next line name', 'myrNameComment')
token(21, 'two words', 'myrQuotedName')
token(21, 'notes', 'myrReference')
token(22, 'settingsOnly', 'myrName')
token(22, 'settings only', 'json5String')
token(24, 'afterComment', 'myrName')

-- Editing a nested value must not leave the following grid in JSON5 syntax.
vim.api.nvim_buf_set_lines(0, 4, 5, false, {'  nested: {values: [{text: "new } value"}]},'})
token(5, 'new } value', 'json5String')
token(14, 'empty', 'myrEmpty')
vim.cmd('runtime syntax/myr.vim')
token(14, 'café', 'myrReference')

-- A +LINE entry point must recover context even far into nested settings.
local long = {'pane long { payload: ['}
for _ = 1, 300 do table.insert(long, '  { text: "rows [empty] }", enabled: true },') end
table.insert(long, ']}')
table.insert(long, 'screen long [long empty] cols < 80 [long]')
vim.api.nvim_buf_set_lines(0, 0, -1, false, long)
token(301, 'rows', 'json5String')
token(301, 'true', 'json5Boolean')
token(303, 'empty', 'myrEmpty')
token(303, 'cols', 'myrDimension')

-- Grid-local sizing is JSON5, followed by pane references rather than an array.
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'screen sized [',
  "  {columns: [24, '1fr'], rows: [3, '2fr'], columnGap: 2, rowGap: 1}",
  '  header header',
  '  sidebar body',
  '] cols < 80 [ {rows: [3, "1fr"]} header',
  '  body',
  ']',
})
vim.cmd('redraw')
token(2, 'columns', 'json5Key')
token(2, '24', 'json5Number')
token(2, '1fr', 'json5String')
token(2, 'columnGap', 'json5Key')
token(3, 'header', 'myrReference')
token(5, 'cols', 'myrDimension')
token(5, 'rows', 'json5Key')
token(5, 'header', 'myrReference')

vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'app {',
  "  startScreen: 'Overview',",
  "  custom: {banner: 'My workspace', enabled: true, limit: 0x10},",
  '}',
  'screen Overview [table]',
})
vim.cmd('redraw')
token(1, 'app', 'myrDeclaration')
token(2, 'startScreen', 'json5Key')
token(2, 'Overview', 'json5String')
token(3, 'custom', 'json5Key')
token(3, 'true', 'json5Boolean')
token(3, '0x10', 'json5Number')
token(5, 'table', 'myrReference')

-- Group declarations are contextual; existing panes called group or rows still work.
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'pane group {}',
  'screen flat [group rows]',
  'screen nested [',
  '  work side',
  '  group /* local */ work [',
  "    {columns: ['1fr'], rowGap: 1}",
  '    inner',
  "    group 'inner' [group] rows < 12 [rows]",
  '  ] /* variant */ (cols < 40 && rows < 10) [group]',
  '  group // name on next line',
  '    "side" [rows]',
  ']',
  'screen after [group]',
})
vim.cmd('redraw')
token(1, 'group', 'myrName')
token(2, 'group', 'myrReference')
token(2, 'rows', 'myrReference')
token(4, 'work', 'myrReference')
token(5, 'group', 'myrGroup')
token(5, 'local', 'myrNameComment')
token(5, 'work', 'myrName')
token(6, 'columns', 'json5Key')
token(6, '1fr', 'json5String')
token(7, 'inner', 'myrReference')
token(8, 'group', 'myrGroup')
token(8, "'inner'", 'myrQuotedName')
token(8, '[group]', 'myrReference', 1)
token(8, 'rows <', 'myrDimension')
token(8, '<', 'myrOperator')
token(8, '12', 'myrBound')
token(8, '[rows]', 'myrReference', 1)
token(9, 'variant', 'myrConditionComment')
token(9, '(', 'myrDelimiter')
token(9, 'cols', 'myrDimension')
token(10, 'group', 'myrGroup')
token(11, '"side"', 'myrQuotedName')
token(13, 'screen', 'myrDeclaration')
vim.api.nvim_buf_set_lines(0, 5, 6, false, {"    {columns: ['1fr', {note: ']'}]}"})
vim.cmd('redraw')
token(6, "']'", 'json5String')
token(7, 'inner', 'myrReference')
token(9, 'variant', 'myrConditionComment')
token(9, '(', 'myrDelimiter')
token(9, 'cols', 'myrDimension')

-- Existing application/example files and temporary scoped buffers share detection.
local framework = root .. '/crates/myr'
for _, path in ipairs({
  framework .. '/examples/layout/app.myr',
  framework .. '/examples/layout/user.myr',
  framework .. '/examples/layout/example.myr',
  vim.fn.tempname() .. '/ui.myr',
}) do open(path) end
vim.cmd('enew!')
vim.cmd('setlocal filetype=json5')
vim.cmd('doautocmd myr_filetype BufNewFile ui.myr')
equal(vim.bo.filetype, 'json5', 'explicit filetype remains selected')

-- Highlight links inherit the user's theme rather than assigning palette colors.
for name, target in pairs({myrDeclaration = 'Keyword', myrName = 'Type',
  myrReference = 'Identifier', myrEmpty = 'Special', myrComment = 'Comment'}) do
  equal(vim.api.nvim_get_hl(0, {name = name}).link, target, name .. ' theme link')
end
print(('layout syntax: %d checks passed'):format(checks))
vim.cmd('qa!')
