local M = {}
local api, uv = vim.api, vim.uv
local catalogs, base
local sessions = {}

-- The server reopens its catalog on change. Give it only a bounded private
-- copy, so swapping the selected file for a link or pipe cannot affect it.
local function snapshot(path)
  local before = uv.fs_lstat(path)
  if not before or before.type ~= 'file' or before.size == 0 or before.size > 4 * 1024 * 1024 then return end
  -- A pipe can replace the file after lstat. Keep O_NONBLOCK even if luv omits the constant.
  local nonblock = uv.constants.O_NONBLOCK or ({ Darwin = 4, Linux = 2048 })[uv.os_uname().sysname]
  if not nonblock then return end
  local flags = bit.bor(nonblock, uv.constants.O_NOFOLLOW or 0)
  local fd = uv.fs_open(path, flags, 0)
  if not fd then return end
  local stat = uv.fs_fstat(fd)
  local data
  if stat and stat.type == 'file' and stat.dev == before.dev and stat.ino == before.ino then
    data = uv.fs_read(fd, before.size + 1, 0)
  end
  uv.fs_close(fd)
  if not data or #data ~= before.size then return end

  local copy = vim.fn.tempname()
  fd = uv.fs_open(copy, 'wx', 384) -- 0600
  if not fd then return end
  local written = uv.fs_write(fd, data, 0)
  uv.fs_close(fd)
  if written == #data then return copy end
  uv.fs_unlink(copy)
end

local function stop(buf)
  local session = sessions[buf]
  if not session then return end
  sessions[buf] = nil
  local client = vim.lsp.get_client_by_id(session.id)
  if client then
    if client.attached_buffers[buf] then vim.lsp.buf_detach_client(buf, client.id) end
    client:stop()
  end
  if session.copy then uv.fs_unlink(session.copy) end
end

local function attach(buf)
  local name = api.nvim_buf_get_name(buf)
  if vim.bo[buf].filetype ~= 'myr' or vim.bo[buf].buftype ~= '' then return stop(buf) end
  local session = sessions[buf]
  if session and session.name == name and vim.lsp.get_client_by_id(session.id) then return end
  stop(buf)
  local config = vim.deepcopy(base)
  config.name = 'myr'
  config.root_dir = vim.fs.dirname(name)
  local path = rawget(catalogs, name)
  local copy = path and snapshot(path)
  if copy then
    vim.list_extend(config.cmd, { '--catalog', copy })
  elseif path then
    vim.notify('Myr catalog unavailable. Using syntax checks only.', vim.log.levels.WARN)
  end
  local id = vim.lsp.start(config, { bufnr = buf, reuse_client = function() return false end })
  if id then
    sessions[buf] = { id = id, name = name, copy = copy }
  elseif copy then
    uv.fs_unlink(copy)
  end
end

function M.restart()
  assert(catalogs, 'Use setup({ catalogs = ... }) for per-buffer restart')
  local buf = api.nvim_get_current_buf()
  stop(buf)
  attach(buf)
end

function M.setup(options)
  if vim.fn.has('nvim-0.11') == 0 then
    vim.notify('Myr LSP requires Neovim 0.11+. Syntax remains available; see :help myr.', vim.log.levels.WARN)
    return false
  end
  options = vim.tbl_extend('force', {}, options or {})
  local paths = options.catalogs
  options.catalogs = nil
  vim.lsp.config('myr', options)
  local command = vim.lsp.config.myr.cmd
  if type(command) == 'table' and vim.fn.executable(command[1]) ~= 1 then
    vim.notify('Myr server not found. Run :checkhealth myr for installation advice.', vim.log.levels.WARN)
    return false
  end
  if paths ~= nil then
    assert(type(paths) == 'table', 'Expected a map of absolute file and catalog paths')
    assert(type(command) == 'table' and not vim.tbl_contains(command, '--catalog'),
      'Use a command list without --catalog when selecting catalogs per buffer')
    for file, path in pairs(paths) do
      assert(type(file) == 'string' and file:sub(1, 1) == '/'
        and type(path) == 'string' and path:sub(1, 1) == '/', 'Expected absolute file and catalog paths')
    end
  end

  local group = api.nvim_create_augroup('MyrCatalogs', { clear = true })
  for buf in pairs(sessions) do stop(buf) end
  catalogs = vim.deepcopy(paths)
  base = paths and vim.deepcopy(vim.lsp.config.myr)
  if not catalogs then
    vim.lsp.enable('myr')
    return true
  end
  vim.lsp.enable('myr', false)
  api.nvim_create_autocmd({ 'FileType', 'BufFilePost', 'BufReadPost' }, {
    group = group, callback = function(event) attach(event.buf) end,
  })
  api.nvim_create_autocmd({ 'BufUnload', 'BufReadPre', 'BufFilePre' }, {
    group = group, callback = function(event) stop(event.buf) end,
  })
  for _, buf in ipairs(api.nvim_list_bufs()) do
    if api.nvim_buf_is_loaded(buf) then attach(buf) end
  end
  return true
end
return M
