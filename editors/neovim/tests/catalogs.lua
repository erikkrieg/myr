local source = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
local api, uv = vim.api, vim.uv
vim.opt.runtimepath = { vim.env.MYR_NVIM_RUNTIME or source, vim.env.VIMRUNTIME }
vim.o.packpath, vim.o.modeline, vim.o.hidden = '', false, true
vim.cmd('filetype on')
vim.cmd('syntax enable')

local root = vim.fn.tempname()
vim.fn.mkdir(root .. '/.git', 'p')
root = assert(uv.fs_realpath(root))
local fixture = source .. '/../../crates/myr-lsp/tests/fixtures/completion.catalog.json'
local base = table.concat(vim.fn.readfile(fixture), '\n')
local function export(path, key, description)
  local catalog = vim.json.decode(base)
  catalog.app_settings = { { path = { key }, kind = 'boolean', description = description } }
  assert(vim.fn.writefile({ vim.json.encode(catalog) }, path) == 0)
end

local left, right, other = root .. '/left.myr', root .. '/right.myr', root .. '/other.myr'
local first, second = root .. '/first catalog.json', root .. '/second.json'
export(first, 'dense', 'First option')
export(second, 'quiet', 'Second option')
export(root .. '/other.catalog.json', 'dense', 'Unselected')
local myr = require('myr')
local versions = {}
local publish = 'textDocument/publishDiagnostics'
local options = {
  cmd = { vim.fn.fnamemodify(assert(arg[1]), ':p'), '--stdio' },
  catalogs = { [left] = first, [right] = second },
  flags = { debounce_text_changes = 0 },
  handlers = { [publish] = function(err, result, ctx, config)
    vim.lsp.handlers[publish](err, result, ctx, config)
    versions[ctx.client_id] = result.version
  end },
}
assert(not pcall(myr.setup, { cmd = options.cmd, catalogs = { [left] = 'relative.json' } }))
assert(myr.setup(options))

local function open(file)
  assert(vim.fn.writefile({ 'app {}' }, file) == 0)
  vim.cmd('edit ' .. vim.fn.fnameescape(file))
  assert(vim.bo.filetype == 'myr' and vim.b.current_syntax == 'myr')
  return api.nvim_get_current_buf()
end

local function client(buf)
  local clients
  assert(vim.wait(5000, function()
    clients = vim.lsp.get_clients({ bufnr = buf, name = 'myr' })
    return #clients == 1 and versions[clients[1].id] ~= nil
  end, 10), 'Expected exactly one initialized Myr client')
  return clients[1]
end

local function check(buf, key, description)
  local server = client(buf)
  local function edit(line)
    api.nvim_buf_set_lines(buf, 0, -1, false, { line })
    local tick = api.nvim_buf_get_changedtick(buf)
    assert(vim.wait(3000, function() return versions[server.id] == tick end, 10), 'Stale diagnostics')
    return vim.diagnostic.get(buf)
  end
  local function request(method, column)
    local reply = assert(server:request_sync('textDocument/' .. method, {
      textDocument = { uri = vim.uri_from_bufnr(buf) }, position = { line = 0, character = column },
    }, 2000, buf))
    assert(not reply.err, vim.inspect(reply.err))
    return reply.result
  end
  local valid = 'app {dense:true, quiet:true}'
  assert(#edit(valid) == 0)
  local labels = {}
  for _, item in ipairs(request('completion', 5)) do labels[item.label] = true end
  assert(labels.startScreen)
  for _, setting in ipairs({ 'dense', 'quiet' }) do
    assert((labels[setting] == true) == (key == setting), setting)
    local hover = request('hover', valid:find(setting .. ':') + #setting)
    local text = type(hover) == 'table' and hover.contents.value or ''
    if key == setting then
      assert(text:find(description, 1, true) and text:find('User', 1, true), text)
    else
      assert(not text:find('option') and not text:find('Unselected'), text)
    end
  end
  local errors = edit('app {dense:1, quiet:1}')
  if key then
    assert(#errors == 1 and errors[1].message:find('Expected Boolean for ' .. key, 1, true))
  else
    assert(#errors == 0 and #edit('app {') > 0)
  end
  return server.id
end

local a, b, c = open(left), open(right), open(other)
local initial = check(a, 'dense', 'First option')
local sibling = check(b, 'quiet', 'Second option')
assert(initial ~= sibling)
check(c)

api.nvim_set_current_buf(a)
export(first, 'dense', 'Revised option')
vim.cmd('edit!')
check(a, 'dense', 'Revised option')
local previous = client(a)
myr.restart()
assert(check(a, 'dense', 'Revised option') ~= previous.id)
assert(not uv.fs_lstat(previous.config.cmd[4]), 'Old snapshot retained')
assert(check(b, 'quiet', 'Second option') == sibling)

assert(uv.fs_unlink(first))
assert(uv.fs_symlink(second, first))
check(a, 'dense', 'Revised option')
myr.restart()
check(a)
assert(uv.fs_unlink(first))
assert(vim.system({ 'mkfifo', first }):wait(2000).code == 0)
myr.restart()
check(a)
assert(uv.fs_unlink(first))
local fd = assert(uv.fs_open(first, 'wx', 384))
assert(uv.fs_ftruncate(fd, 4 * 1024 * 1024 + 1))
assert(uv.fs_close(fd))
myr.restart()
check(a)
assert(uv.fs_unlink(first))
export(first, 'dense', 'Recovered option')
myr.restart()
check(a, 'dense', 'Recovered option')
api.nvim_buf_set_name(a, root .. '/renamed.myr')
check(a)
assert(check(b, 'quiet', 'Second option') == sibling)

for _, buf in ipairs({ a, b, c }) do api.nvim_buf_delete(buf, { force = true }) end
assert(vim.wait(5000, function() return #vim.lsp.get_clients({ name = 'myr' }) == 0 end, 20))
vim.fn.delete(root, 'rf')
print('Neovim isolated two catalogs and syntax-only checks across reload, restart and rename')
