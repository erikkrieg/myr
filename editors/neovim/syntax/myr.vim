" Syntax for the framework's declarations, JSON5 settings and responsive grids.
if exists('b:current_syntax')
  finish
endif

syntax case match
syntax include @MyrJSON5 syntax/json5.vim
unlet! b:current_syntax

" Extend the bundled JSON5 syntax for single-quoted keys and additional escapes.
syntax match json5Key /'\%([^'\\]\|\\.\)*'\ze\_s*:/ contained contains=json5Escape
syntax match json5Escape /\\x\x\{2}\|\\0\|\\$/ contained
syntax match json5Number /[-+]\=NaN/ contained

syntax region myrComment start=+//+ end=+$+ contains=@Spell
syntax region myrComment start=+/\*+ end=+\*/+ contains=@Spell
syntax region myrNameComment start=+//+ end=+$+ contained contains=@Spell nextgroup=myrName,myrQuotedName,myrNameComment skipwhite skipnl
syntax region myrNameComment start=+/\*+ end=+\*/+ contained contains=@Spell nextgroup=myrName,myrQuotedName,myrNameComment skipwhite skipnl

" Bare names follow Parser::name, including Unicode and punctuation, but stop at comments.
let s:bare = '\%(\%([[:space:]\[\]{}():<>=,&|"'']\|//\|/\*\)\@!.\)\+'
execute 'syntax match myrName #' . s:bare . '# contained'
execute 'syntax match myrReference #' . s:bare . '# contained'
syntax region myrQuotedName start=+"+ skip=+\\.+ end=+"+ contained contains=json5Escape
syntax region myrQuotedName start=+'+ skip=+\\.+ end=+'+ contained contains=json5Escape
syntax region myrQuotedReference start=+"+ skip=+\\.+ end=+"+ contained contains=json5Escape
syntax region myrQuotedReference start=+'+ skip=+\\.+ end=+'+ contained contains=json5Escape
syntax keyword myrDeclaration pane screen nextgroup=myrName,myrQuotedName,myrNameComment skipwhite skipnl
syntax keyword myrDeclaration app
syntax keyword myrDimension cols rows
syntax match myrBound /\<\d\+\>/
syntax match myrOperator /[<>]=\=\|&&\|||/
syntax match myrDelimiter /[()]/

syntax keyword myrEmpty empty contained
syntax match myrEmpty /"empty"\|'empty'/ contained
let s:gap = '\%(\_s\|//[^\n]*\n\|/\*\_.\{-}\*/\)*'
let s:quoted = '\%("\%([^"\\]\|\\.\)*"\|''\%([^''\\]\|\\.\)*''\)'
execute 'syntax match myrGroup #\<group\>\ze' . s:gap . '\%(' . s:quoted . '\|' . s:bare . '\)' . s:gap . '\[# contained nextgroup=myrName,myrQuotedName,myrNameComment skipwhite skipnl'
syntax region myrConditionComment start=+//+ end=+$+ contained contains=@Spell nextgroup=myrCondition,myrConditionComment skipwhite skipnl
syntax region myrConditionComment start=+/\*+ end=+\*/+ contained contains=@Spell nextgroup=myrCondition,myrConditionComment skipwhite skipnl
syntax region myrCondition start=/\<\%(cols\|rows\)\>\|(/ end=/\ze\[/ contained transparent contains=myrDimension,myrBound,myrOperator,myrDelimiter,myrComment nextgroup=myrGrid skipwhite skipnl
syntax region myrGrid matchgroup=myrDelimiter start=/\[/ end=/\]/ contains=myrReference,myrQuotedReference,myrEmpty,myrComment,myrSettings,myrGroup,myrGrid nextgroup=myrCondition,myrConditionComment skipwhite skipnl

" Recursive regions keep JSON5 arrays distinct from grids and shield closing braces in strings.
syntax region myrSettings matchgroup=myrDelimiter start=/{/ end=/}/ transparent contains=@MyrJSON5,myrSettings,myrJSONArray
syntax region myrJSONArray matchgroup=myrDelimiter start=/\[/ end=/\]/ contained transparent contains=@MyrJSON5,myrSettings,myrJSONArray

highlight default link myrGroup Keyword
highlight default link myrDeclaration Keyword
highlight default link myrName Type
highlight default link myrQuotedName Type
highlight default link myrReference Identifier
highlight default link myrQuotedReference Identifier
highlight default link myrEmpty Special
highlight default link myrDimension Type
highlight default link myrBound Number
highlight default link myrOperator Operator
highlight default link myrDelimiter Delimiter
highlight default link myrComment Comment
highlight default link myrNameComment Comment
highlight default link myrConditionComment Comment

" Scoped buffers may open far below the first settings block via +LINE.
syntax sync fromstart
let b:current_syntax = 'myr'
