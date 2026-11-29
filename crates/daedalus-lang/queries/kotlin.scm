; Highlights for tree-sitter-kotlin-ng (the crate ships no query).
; Earlier patterns win when two capture the same node.

(line_comment) @comment
(block_comment) @comment

(string_literal) @string
(multiline_string_literal) @string
(character_literal) @string
(escape_sequence) @string.escape

(number_literal) @number
(float_literal) @number

(annotation) @attribute
(file_annotation) @attribute
; The annotation's name keeps the annotation colour, not the type colour.
(annotation (user_type (identifier) @attribute))
(annotation (constructor_invocation (user_type (identifier) @attribute)))

(function_declaration name: (identifier) @function)
(call_expression (identifier) @function.call)
(call_expression (navigation_expression (identifier) @function.call .))

(class_declaration name: (identifier) @type)
(object_declaration (identifier) @type)
(user_type (identifier) @type)
(type_alias (identifier) @type)

[
  (class_modifier)
  (member_modifier)
  (inheritance_modifier)
  (function_modifier)
  (property_modifier)
  (visibility_modifier)
  (parameter_modifier)
  (platform_modifier)
  (variance_modifier)
  (reification_modifier)
] @keyword

[
  "as" "by" "catch" "class" "companion" "constructor" "do" "else" "enum"
  "finally" "for" "fun" "get" "if" "import" "in" "init" "interface" "is"
  "object" "package" "return" "set" "super" "this" "throw" "try" "typealias"
  "val" "var" "when" "where" "while"
] @keyword
