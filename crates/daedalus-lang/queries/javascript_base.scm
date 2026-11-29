; Base JavaScript highlights for tree-sitter-typescript, whose own query only
; covers the TypeScript additions.

(comment) @comment

[(string) (template_string)] @string
(regex) @string.regex
(escape_sequence) @string.escape
(number) @number

(decorator) @attribute

(function_declaration name: (identifier) @function)
(method_definition name: (property_identifier) @function.method)
(call_expression function: (identifier) @function.call)
(call_expression function: (member_expression property: (property_identifier) @function.method))

(class_declaration name: (type_identifier) @type)
(new_expression constructor: (identifier) @constructor)

[(true) (false) (null) (undefined)] @constant.builtin
(this) @variable.builtin
(super) @variable.builtin

[
  "as" "async" "await" "break" "case" "catch" "class" "const" "continue"
  "debugger" "default" "delete" "do" "else" "export" "extends" "finally" "for"
  "from" "function" "get" "if" "import" "in" "instanceof" "let" "new" "of"
  "return" "set" "static" "switch" "throw" "try" "typeof" "var" "void"
  "while" "with" "yield"
] @keyword
