//! `Node`: CSharpier's generated dispatch from a node to its printer.

use super::prelude::*;
use SyntaxKind as K;

/// `Node.Print`.
pub(crate) fn print<'a>(node: Node<'a>, c: &mut Context<'a>) {
  if c.ignores && csharpier_ignore::is_node_ignored(node) {
    let unformatted_code = csharpier_ignore::print_without_formatting_trimmed(node, c);
    return if node.is_statement() {
      c.concat(|c| {
        c.emit(extra_new_lines::print(node));
        c.text(unformatted_code);
      })
    } else {
      c.text(unformatted_code)
    };
  }
  if !c.enter_node() {
    return c.null();
  }
  dispatch(node, c);
  c.depth -= 1;
}

/// `Node.Print` of a node that may be missing.
pub(crate) fn print_opt<'a>(node: Option<Node<'a>>, c: &mut Context<'a>) {
  match node {
    Some(node) => print(node, c),
    None => c.null(),
  }
}

/// `Node.Print`, to the side: a piece to place later.
pub(crate) fn piece<'a>(node: Node<'a>, c: &mut Context<'a>) -> Doc<'a> {
  c.piece(|c| print(node, c))
}

fn dispatch<'a>(node: Node<'a>, c: &mut Context<'a>) {
  let n = node;
  match node.kind() {
    K::IdentifierName => identifier_name::print(IdentifierNameSyntax(n), c),
    K::SimpleMemberAccessExpression | K::PointerMemberAccessExpression => {
      member_access_expression::print(MemberAccessExpressionSyntax(n), c)
    }
    K::InvocationExpression => invocation_expression::print(InvocationExpressionSyntax(n), c),
    K::Argument => argument::print(ArgumentSyntax(n), c),
    K::ArgumentList => argument_list::print(ArgumentListSyntax(n), c),
    K::PredefinedType => predefined_type::print(PredefinedTypeSyntax(n), c),
    K::GenericName => generic_name::print(GenericNameSyntax(n), c),
    K::TypeArgumentList => type_argument_list::print(TypeArgumentListSyntax(n), c),
    K::QualifiedName => qualified_name::print(QualifiedNameSyntax(n), c),
    K::AliasQualifiedName => alias_qualified_name::print(AliasQualifiedNameSyntax(n), c),
    K::ExpressionStatement => expression_statement::print(ExpressionStatementSyntax(n), c),
    K::LocalDeclarationStatement => {
      local_declaration_statement::print(LocalDeclarationStatementSyntax(n), c)
    }
    K::VariableDeclaration => variable_declaration::print(VariableDeclarationSyntax(n), c),
    K::VariableDeclarator => variable_declarator::print(VariableDeclaratorSyntax(n), c),
    K::EqualsValueClause => equals_value_clause::print(EqualsValueClauseSyntax(n), c),
    K::Block => block::print(BlockSyntax(n), c),
    K::ReturnStatement => return_statement::print(ReturnStatementSyntax(n), c),
    K::IfStatement => if_statement::print(IfStatementSyntax(n), c),
    K::ElseClause => else_clause::print(ElseClauseSyntax(n), c),
    K::Parameter => parameter::print(ParameterSyntax(n), c),
    K::ParameterList => parameter_list::print(ParameterListSyntax(n), c),
    K::BracketedParameterList => {
      bracketed_parameter_list::print(BracketedParameterListSyntax(n), c)
    }
    K::BracketedArgumentList => bracketed_argument_list::print(BracketedArgumentListSyntax(n), c),
    K::ElementAccessExpression => {
      element_access_expression::print(ElementAccessExpressionSyntax(n), c)
    }
    K::ElementBindingExpression => {
      element_binding_expression::print(ElementBindingExpressionSyntax(n), c)
    }
    K::ObjectCreationExpression => {
      object_creation_expression::print(ObjectCreationExpressionSyntax(n), c)
    }
    K::ImplicitObjectCreationExpression => {
      implicit_object_creation_expression::print(ImplicitObjectCreationExpressionSyntax(n), c)
    }
    K::AnonymousObjectCreationExpression => {
      anonymous_object_creation_expression::print(AnonymousObjectCreationExpressionSyntax(n), c)
    }
    K::AnonymousObjectMemberDeclarator => {
      anonymous_object_member_declarator::print(AnonymousObjectMemberDeclaratorSyntax(n), c)
    }
    K::AnonymousMethodExpression => {
      anonymous_method_expression::print(AnonymousMethodExpressionSyntax(n), c)
    }
    K::ArrayCreationExpression => {
      array_creation_expression::print(ArrayCreationExpressionSyntax(n), c)
    }
    K::ArrayRankSpecifier => array_rank_specifier::print(ArrayRankSpecifierSyntax(n), c),
    K::ArrayType => array_type::print(ArrayTypeSyntax(n), c),
    K::ArrowExpressionClause => arrow_expression_clause::print(ArrowExpressionClauseSyntax(n), c),
    K::AttributeList => attribute_list::print(AttributeListSyntax(n), c),
    K::AwaitExpression => await_expression::print(AwaitExpressionSyntax(n), c),
    K::BaseExpression => base_expression::print(BaseExpressionSyntax(n), c),
    K::NameColon | K::ExpressionColon => {
      base_expression_colon::print(BaseExpressionColonSyntax(n), c)
    }
    K::FieldDeclaration | K::EventFieldDeclaration => {
      base_field_declaration::print(BaseFieldDeclarationSyntax(n), c)
    }
    K::MethodDeclaration
    | K::OperatorDeclaration
    | K::ConversionOperatorDeclaration
    | K::ConstructorDeclaration
    | K::DestructorDeclaration => base_method_declaration::print(n, c),
    K::PropertyDeclaration | K::EventDeclaration | K::IndexerDeclaration => {
      base_property_declaration::print(BasePropertyDeclarationSyntax(n), c)
    }
    K::ClassDeclaration
    | K::StructDeclaration
    | K::UnionDeclaration
    | K::InterfaceDeclaration
    | K::RecordDeclaration
    | K::RecordStructDeclaration
    | K::EnumDeclaration
    | K::ExtensionBlockDeclaration => base_type_declaration::print(BaseTypeDeclarationSyntax(n), c),
    K::OrPattern | K::AndPattern => binary_pattern::print(BinaryPatternSyntax(n), c),
    K::BreakStatement => break_statement::print(BreakStatementSyntax(n), c),
    K::CasePatternSwitchLabel => {
      case_pattern_switch_label::print(CasePatternSwitchLabelSyntax(n), c)
    }
    K::CaseSwitchLabel => case_switch_label::print(CaseSwitchLabelSyntax(n), c),
    K::CastExpression => cast_expression::print(CastExpressionSyntax(n), c),
    K::CatchClause => catch_clause::print(CatchClauseSyntax(n), c),
    K::CheckedExpression | K::UncheckedExpression => {
      checked_expression::print(CheckedExpressionSyntax(n), c)
    }
    K::CheckedStatement | K::UncheckedStatement => {
      checked_statement::print(CheckedStatementSyntax(n), c)
    }
    K::ClassConstraint | K::StructConstraint => {
      class_or_struct_constraint::print(ClassOrStructConstraintSyntax(n), c)
    }
    K::CollectionExpression => collection_expression::print(CollectionExpressionSyntax(n), c),
    K::ForEachStatement | K::ForEachVariableStatement => {
      common_for_each_statement::print(CommonForEachStatementSyntax(n), c)
    }
    K::CompilationUnit => compilation_unit::print(CompilationUnitSyntax(n), c),
    K::ConditionalAccessExpression => {
      conditional_access_expression::print(ConditionalAccessExpressionSyntax(n), c)
    }
    K::ConditionalExpression => conditional_expression::print(ConditionalExpressionSyntax(n), c),
    K::ConstantPattern => constant_pattern::print(ConstantPatternSyntax(n), c),
    K::ConstructorConstraint => constructor_constraint::print(ConstructorConstraintSyntax(n), c),
    K::ContinueStatement => continue_statement::print(ContinueStatementSyntax(n), c),
    K::DeclarationExpression => declaration_expression::print(DeclarationExpressionSyntax(n), c),
    K::DeclarationPattern => declaration_pattern::print(DeclarationPatternSyntax(n), c),
    K::DefaultConstraint => default_constraint::print(DefaultConstraintSyntax(n), c),
    K::DefaultExpression => default_expression::print(DefaultExpressionSyntax(n), c),
    K::DefaultSwitchLabel => default_switch_label::print(DefaultSwitchLabelSyntax(n), c),
    K::DelegateDeclaration => delegate_declaration::print(DelegateDeclarationSyntax(n), c),
    K::DiscardDesignation => discard_designation::print(DiscardDesignationSyntax(n), c),
    K::DiscardPattern => discard_pattern::print(DiscardPatternSyntax(n), c),
    K::DoStatement => do_statement::print(DoStatementSyntax(n), c),
    K::EmptyStatement => empty_statement::print(EmptyStatementSyntax(n), c),
    K::EnumMemberDeclaration => enum_member_declaration::print(EnumMemberDeclarationSyntax(n), c),
    K::ExplicitInterfaceSpecifier => {
      explicit_interface_specifier::print(ExplicitInterfaceSpecifierSyntax(n), c)
    }
    K::ExpressionElement => expression_element::print(ExpressionElementSyntax(n), c),
    K::ExternAliasDirective => {
      extern_alias_directive::print(ExternAliasDirectiveSyntax(n), c, true)
    }
    K::FileScopedNamespaceDeclaration => {
      file_scoped_namespace_declaration::print(FileScopedNamespaceDeclarationSyntax(n), c)
    }
    K::FinallyClause => finally_clause::print(FinallyClauseSyntax(n), c),
    K::FixedStatement => fixed_statement::print(FixedStatementSyntax(n), c),
    K::ForStatement => for_statement::print(ForStatementSyntax(n), c),
    K::FromClause => from_clause::print(FromClauseSyntax(n), c),
    K::FunctionPointerType => function_pointer_type::print(FunctionPointerTypeSyntax(n), c),
    K::GlobalStatement => global_statement::print(GlobalStatementSyntax(n), c),
    K::GotoStatement | K::GotoCaseStatement | K::GotoDefaultStatement => {
      goto_statement::print(GotoStatementSyntax(n), c)
    }
    K::GroupClause => group_clause::print(GroupClauseSyntax(n), c),
    K::ImplicitArrayCreationExpression => {
      implicit_array_creation_expression::print(ImplicitArrayCreationExpressionSyntax(n), c)
    }
    K::ImplicitElementAccess => implicit_element_access::print(ImplicitElementAccessSyntax(n), c),
    K::ImplicitStackAllocArrayCreationExpression => {
      implicit_stack_alloc_array_creation_expression::print(
        ImplicitStackAllocArrayCreationExpressionSyntax(n),
        c,
      )
    }
    K::IncompleteMember => incomplete_member::print(IncompleteMemberSyntax(n), c),
    K::ObjectInitializerExpression
    | K::CollectionInitializerExpression
    | K::ArrayInitializerExpression
    | K::ComplexElementInitializerExpression
    | K::WithInitializerExpression => {
      initializer_expression::print(InitializerExpressionSyntax(n), c)
    }
    K::InterpolatedStringExpression => {
      interpolated_string_expression::print(InterpolatedStringExpressionSyntax(n), c)
    }
    K::InterpolatedStringText => {
      interpolated_string_text::print(InterpolatedStringTextSyntax(n), c)
    }
    K::Interpolation => interpolation::print(InterpolationSyntax(n), c),
    K::IsPatternExpression => is_pattern_expression::print(IsPatternExpressionSyntax(n), c),
    K::JoinClause => join_clause::print(JoinClauseSyntax(n), c),
    K::LabeledStatement => labeled_statement::print(LabeledStatementSyntax(n), c),
    K::LetClause => let_clause::print(LetClauseSyntax(n), c),
    K::ListPattern => list_pattern::print(ListPatternSyntax(n), c),
    K::LocalFunctionStatement => {
      local_function_statement::print(LocalFunctionStatementSyntax(n), c)
    }
    K::LockStatement => lock_statement::print(LockStatementSyntax(n), c),
    K::MakeRefExpression => make_ref_expression::print(MakeRefExpressionSyntax(n), c),
    K::MemberBindingExpression => {
      member_binding_expression::print(MemberBindingExpressionSyntax(n), c)
    }
    K::NameEquals => name_equals::print(NameEqualsSyntax(n), c),
    K::NamespaceDeclaration => namespace_declaration::print(NamespaceDeclarationSyntax(n), c),
    K::NullableType => nullable_type::print(NullableTypeSyntax(n), c),
    K::OmittedArraySizeExpression => c.null(),
    K::OmittedTypeArgument => c.null(),
    K::OrderByClause => order_by_clause::print(OrderByClauseSyntax(n), c),
    K::ParenthesizedExpression => {
      parenthesized_expression::print(ParenthesizedExpressionSyntax(n), c)
    }
    K::ParenthesizedLambdaExpression => {
      parenthesized_lambda_expression::print(ParenthesizedLambdaExpressionSyntax(n), c)
    }
    K::ParenthesizedPattern => parenthesized_pattern::print(ParenthesizedPatternSyntax(n), c),
    K::ParenthesizedVariableDesignation => {
      parenthesized_variable_designation::print(ParenthesizedVariableDesignationSyntax(n), c)
    }
    K::PointerType => pointer_type::print(PointerTypeSyntax(n), c),
    K::PostIncrementExpression
    | K::PostDecrementExpression
    | K::SuppressNullableWarningExpression => {
      postfix_unary_expression::print(PostfixUnaryExpressionSyntax(n), c)
    }
    K::UnaryPlusExpression
    | K::UnaryMinusExpression
    | K::BitwiseNotExpression
    | K::LogicalNotExpression
    | K::PreIncrementExpression
    | K::PreDecrementExpression
    | K::AddressOfExpression
    | K::PointerIndirectionExpression
    | K::IndexExpression => prefix_unary_expression::print(PrefixUnaryExpressionSyntax(n), c),
    K::PrimaryConstructorBaseType => {
      primary_constructor_base_type::print(PrimaryConstructorBaseTypeSyntax(n), c)
    }
    K::QueryBody => query_body::print(QueryBodySyntax(n), c),
    K::QueryContinuation => query_continuation::print(QueryContinuationSyntax(n), c),
    K::QueryExpression => query_expression::print(QueryExpressionSyntax(n), c),
    K::RangeExpression => range_expression::print(RangeExpressionSyntax(n), c),
    K::RecursivePattern => recursive_pattern::print(RecursivePatternSyntax(n), c),
    K::RefExpression => ref_expression::print(RefExpressionSyntax(n), c),
    K::RefType => ref_type::print(RefTypeSyntax(n), c),
    K::RefTypeExpression => ref_type_expression::print(RefTypeExpressionSyntax(n), c),
    K::RefValueExpression => ref_value_expression::print(RefValueExpressionSyntax(n), c),
    K::RelationalPattern => relational_pattern::print(RelationalPatternSyntax(n), c),
    K::SelectClause => select_clause::print(SelectClauseSyntax(n), c),
    K::SimpleBaseType => simple_base_type::print(SimpleBaseTypeSyntax(n), c),
    K::SimpleLambdaExpression => {
      simple_lambda_expression::print(SimpleLambdaExpressionSyntax(n), c)
    }
    K::SingleVariableDesignation => {
      single_variable_designation::print(SingleVariableDesignationSyntax(n), c)
    }
    K::SizeOfExpression => size_of_expression::print(SizeOfExpressionSyntax(n), c),
    K::SlicePattern => slice_pattern::print(SlicePatternSyntax(n), c),
    K::SpreadElement => spread_element::print(SpreadElementSyntax(n), c),
    K::StackAllocArrayCreationExpression => {
      stack_alloc_array_creation_expression::print(StackAllocArrayCreationExpressionSyntax(n), c)
    }
    K::SwitchExpression => switch_expression::print(SwitchExpressionSyntax(n), c),
    K::SwitchSection => switch_section::print(SwitchSectionSyntax(n), c),
    K::SwitchStatement => switch_statement::print(SwitchStatementSyntax(n), c),
    K::ThisExpression => this_expression::print(ThisExpressionSyntax(n), c),
    K::ThrowExpression => throw_expression::print(ThrowExpressionSyntax(n), c),
    K::ThrowStatement => throw_statement::print(ThrowStatementSyntax(n), c),
    K::TryStatement => try_statement::print(TryStatementSyntax(n), c),
    K::TupleElement => tuple_element::print(TupleElementSyntax(n), c),
    K::TupleExpression => tuple_expression::print(TupleExpressionSyntax(n), c),
    K::TupleType => tuple_type::print(TupleTypeSyntax(n), c),
    K::TypeConstraint => type_constraint::print(TypeConstraintSyntax(n), c),
    K::TypeOfExpression => type_of_expression::print(TypeOfExpressionSyntax(n), c),
    K::TypeParameter => type_parameter::print(TypeParameterSyntax(n), c),
    K::TypeParameterConstraintClause => {
      type_parameter_constraint_clause::print(TypeParameterConstraintClauseSyntax(n), c)
    }
    K::TypeParameterList => type_parameter_list::print(TypeParameterListSyntax(n), c),
    K::TypePattern => type_pattern::print(TypePatternSyntax(n), c),
    K::NotPattern => unary_pattern::print(UnaryPatternSyntax(n), c),
    K::UnsafeStatement => unsafe_statement::print(UnsafeStatementSyntax(n), c),
    K::UsingDirective => using_directive::print(UsingDirectiveSyntax(n), c, true),
    K::UsingStatement => using_statement::print(UsingStatementSyntax(n), c),
    K::VarPattern => var_pattern::print(VarPatternSyntax(n), c),
    K::WhenClause => when_clause::print(WhenClauseSyntax(n), c),
    K::WhereClause => where_clause::print(WhereClauseSyntax(n), c),
    K::WhileStatement => while_statement::print(WhileStatementSyntax(n), c),
    K::WithElement => with_element::print(WithElementSyntax(n), c),
    K::WithExpression => with_expression::print(WithExpressionSyntax(n), c),
    K::YieldReturnStatement | K::YieldBreakStatement => {
      yield_statement::print(YieldStatementSyntax(n), c)
    }
    kind if nodes::is_assignment_expression(kind) => {
      assignment_expression::print(AssignmentExpressionSyntax(n), c)
    }
    kind if nodes::is_binary_expression(kind) => {
      binary_expression::print(BinaryExpressionSyntax(n), c)
    }
    kind if nodes::is_literal_expression(kind) => {
      literal_expression::print(LiteralExpressionSyntax(n), c)
    }
    _ => unhandled_node::print(n, c),
  }
}
