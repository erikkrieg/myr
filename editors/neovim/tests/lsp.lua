local source = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
local root = vim.env.MYR_NVIM_RUNTIME or source
vim.opt.runtimepath:prepend(root)
vim.cmd('filetype on')
vim.cmd('syntax enable')
require('myr').setup({ cmd = { vim.fn.fnamemodify(arg[1], ':p') } })
local path = vim.fn.tempname() .. '.myr'
vim.fn.writefile({ 'pane records {' }, path)
vim.cmd('edit ' .. vim.fn.fnameescape(path))
assert(vim.bo.filetype == 'myr')
assert(vim.wait(5000, function()
  return #vim.diagnostic.get(0, { severity = vim.diagnostic.severity.ERROR }) > 0
end, 20), 'Myr LSP did not publish an error')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "pane records {title:'Records'}", 'screen Main [records]' })
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Diagnostics did not clear after repair')
local client = assert(vim.lsp.get_clients({ bufnr = 0, name = 'myr' })[1])
local result = assert(client:request_sync('textDocument/documentSymbol', { textDocument = { uri = vim.uri_from_bufnr(0) } }, 2000, 0))
assert(#result.result == 2)
vim.api.nvim_buf_set_lines(0, -1, -1, false, { 'screen main [records]' })
assert(vim.wait(5000, function()
  return #vim.diagnostic.get(0, { severity = vim.diagnostic.severity.WARN }) == 1
end, 20), 'Myr LSP did not publish the case warning')
local warning = vim.diagnostic.get(0, { severity = vim.diagnostic.severity.WARN })[1]
assert(warning.message:find('use "Main"', 1, true))
assert(warning.user_data.lsp.relatedInformation[1].location.range.start.line == 1)
vim.api.nvim_buf_set_lines(0, 2, 3, false, {})
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Case warning did not clear')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  "pane records {title:'Records'}",
  'screen Main [records records empty] cols < 80 [records]',
})
local document = {uri = vim.uri_from_bufnr(0)}
local params = {textDocument = document, position = {line = 1, character = 14},
  context = {includeDeclaration = true}}
assert(vim.wait(5000, function()
  local reply = client:request_sync('textDocument/references', params, 1000, 0)
  return reply and reply.result and #reply.result == 4
end, 20), 'References did not include the span and responsive variant')
local definition = assert(client:request_sync('textDocument/definition', params, 2000, 0))
assert(definition.result.range.start.line == 0)
local edits = assert(client:request_sync('textDocument/formatting', {
  textDocument = document, options = {tabSize = 2, insertSpaces = true},
}, 2000, 0)).result
assert(#edits > 0)
vim.lsp.util.apply_text_edits(edits, vim.api.nvim_get_current_buf(), 'utf-16')
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Formatted grid diagnostics did not clear')
client:stop()
assert(vim.wait(5000, function() return #vim.lsp.get_clients({ name = 'myr' }) == 0 end, 20), 'LSP did not stop')
vim.fn.delete(path)
print('Neovim LSP: attached, diagnosed, repaired, navigated, and stopped')
vim.cmd('qa!')
