// SPDX-License-Identifier: Apache-2.0

//! Resolve nominal types, closed defaults and shared vocabulary restrictions.
//!
//! The current expression resolver links source and vocabulary contracts and
//! checks record/variant defaults before expression typing. Expansion accounting
//! and cancellation remain owned by the expression request.
//!
//! Signature registration precedes defaults so forward nominal references resolve
//! against a complete owner set. Defaults are parsed as closed values and attached
//! only after their initial collection; later shared scope validation checks
//! recursive contracts, restrictions and public closure consistently with vocabularies.
//!
//! Unqualified names stay local. A module import alias selects an explicitly
//! captured module, while vocabulary qualifiers resolve through its exact lock.
//! Cross-module lookup requires public declarations and correct binding/nominal kind.
//! Location scalars remain text, and identity references retain target keys rather
//! than materializing target values. Contract copies preflight nested work before
//! fallible retention so repeated nominal use cannot expand without accounting.

use super::{
    B, BTreeMap, ByteSpan, CancellationToken, ClosedValue, CompositionAlternative,
    CompositionDefinition, CompositionError, CompositionField, CompositionValue, E, ExactNumber,
    FieldPresence, FieldRestrictions, LogicalModuleIdentity, ModuleSymbolIdentity,
    PROJECT_MAX_DEPTH, Resolver, RetainCapacity, Root, SourceCompositionDefinition, SourceLocation,
    T, Token, TokenKind, TryClone, TypeExpr, V, V1_SOURCE_PROFILE, boxed, codes, contract, fail,
    graph, parse_name, parse_reference, profile, reserve, retain, split, text,
};

impl Resolver<'_> {
    /// Resolves all source signature owners before any value evaluation.
    /// Canonicalizes source member order while preserving each nominal owner and visibility.
    pub(in super::super) fn signatures(&mut self, roots: &[Root]) -> Result<(), E> {
        // Resolve every signature before interpreting a default or initializer.
        for root in roots {
            // Use the resolved or expected type when `&root.ty` supplies it.
            if let Some(ty) = &root.ty {
                // Use the result of `ty` for `ty` and propagate any error.
                let ty = self.ty(root, ty)?;
                // Account for this unit of work before examining more input.
                self.step(self.types.len() as u64 + 1, Some(root.location))?;
                self.types
                    .insert(retain(root.owner.try_clone())?, ty)
                    .map_err(|_| fail(codes::LIMIT, Some(root.location)))?;
            } else {
                // Initialize `fields` as an empty collection.
                let mut fields = Vec::new();
                // Initialize `alternatives` as an empty collection.
                let mut alternatives = Vec::new();
                // Visit each `(name, ty)` from `&root.fields` in its existing order.
                for (name, ty) in &root.fields {
                    // Use the result of `ty` for `ty` and propagate any error.
                    let ty = self.ty(root, ty)?;
                    // Account for this unit of work before examining more input.
                    self.step(1, Some(root.location))?;
                    // Check `root.variant` before entering this path.
                    if root.variant {
                        // Reserve capacity before mutating the retained collection.
                        reserve(&mut alternatives, 1)?;
                        // Append the constructed entry to `alternatives`.
                        alternatives.push(CompositionAlternative {
                            tag: retain(name.try_clone())?,
                            ty,
                        });
                    } else {
                        // Reserve capacity before mutating the retained collection.
                        reserve(&mut fields, 1)?;
                        // Append the constructed entry to `fields`.
                        fields.push(CompositionField {
                            name: retain(name.try_clone())?,
                            ty,
                            presence: FieldPresence::Required,
                            restrictions: FieldRestrictions::default(),
                            default: None,
                        });
                    }
                }
                // Sort record fields once so defaults can find their slots by binary search.
                fields.sort_unstable_by(|a, b| a.name.cmp(&b.name));
                // Canonicalize variant alternatives by exact tag spelling.
                alternatives.sort_unstable_by(|a, b| a.tag.cmp(&b.tag));
                // Reserve capacity before mutating the retained collection.
                reserve(&mut self.definitions, 1)?;
                // Append the constructed entry to `self.definitions`.
                self.definitions.push(SourceCompositionDefinition {
                    owner: retain(root.owner.try_clone())?,
                    definition: CompositionDefinition {
                        name: retain(text(root.owner.declaration_name()))?,
                        public: root.public,
                        body: if root.variant {
                            B::Variant(alternatives)
                        } else {
                            B::Record(fields)
                        },
                    },
                });
            }
        }
        self.definitions
            .sort_unstable_by(|a, b| a.owner.cmp(&b.owner));
        Ok(())
    }

    /// Finds the stable owner position in the canonical source definition vector.
    fn source_definition_index(&self, owner: &ModuleSymbolIdentity) -> Option<usize> {
        self.definitions
            .binary_search_by(|definition| definition.owner.cmp(owner))
            .ok()
    }

    /// Borrows one source record or variant without copying its contract.
    pub(in super::super) fn source_definition(
        &self,
        owner: &ModuleSymbolIdentity,
    ) -> Option<&SourceCompositionDefinition> {
        self.source_definition_index(owner)
            .map(|index| &self.definitions[index])
    }

    /// Resolves closed source defaults against the complete nominal type set.
    pub(in super::super) fn source_defaults(&mut self, roots: &[Root]) -> Result<(), E> {
        // Parse closed defaults against the complete set of source and vocabulary types.
        let mut defaults = Vec::new();
        // Visit each `root` from `roots.iter().filter(|r| r.ty.is_none() && !r.variant)` in its
        // existing order.
        for root in roots.iter().filter(|r| r.ty.is_none() && !r.variant) {
            // Use `self` as the definition.
            let definition = self
                .source_definition_index(&root.owner)
                .ok_or_else(|| fail(codes::INVALID_SOURCE, Some(root.location)))?;
            // Visit each `member` from `split(&root.tokens)?` in its existing order.
            for member in split(&root.tokens)? {
                // Use the eq when `member` supplies it.
                if let Some(eq) = member
                    .iter()
                    .position(|t| matches!(t.kind, TokenKind::Equals))
                {
                    let Some(Token {
                        kind: TokenKind::Identifier(name),
                        ..
                    // Keep the remaining allowance at zero once its limit has been reached.
                    }) = member.get(eq.saturating_sub(1))
                    else {
                        // Return the corresponding diagnostic because the source does not match the
                        // required nominal or graph syntax.
                        return Err(fail(codes::INVALID_SOURCE, Some(root.location)));
                    };
                    // Unpack the input into `B::Record(fields)` before processing its components.
                    let B::Record(fields) = &self.definitions[definition].definition.body else {
                        // Return the corresponding diagnostic because the source does not match the
                        // required nominal or graph syntax.
                        return Err(fail(codes::INVALID_SOURCE, Some(root.location)));
                    };
                    // Use `fields` as the field.
                    let field = fields
                        .binary_search_by(|field| field.name.cmp(name))
                        .map_err(|_| fail(codes::INVALID_SOURCE, Some(root.location)))?;
                    // Copy the owned data through the fallible allocation interface.
                    let ty = retain(fields[field].ty.try_clone())?;
                    // Use the result of `value` for `value` and propagate any error.
                    let value = self.value(root, &ty, &member[eq + 1..], 0)?;
                    // Reserve capacity before mutating the retained collection.
                    reserve(&mut defaults, 1)?;
                    // Append the constructed entry to `defaults`.
                    defaults.push((definition, field, closed(value)?));
                }
            }
        }
        // Install together after parsing against the same complete, unchanged signature set.
        for (definition, field, value) in defaults {
            // Unpack the input into `B::Record(fields)` before processing its components.
            let B::Record(fields) = &mut self.definitions[definition].definition.body else {
                // Return the corresponding diagnostic because the source does not match the
                // required nominal or graph syntax.
                return Err(fail(codes::INVALID_SOURCE, None));
            };
            // Set `fields[field].presence` from `FieldPresence::Defaulted`.
            fields[field].presence = FieldPresence::Defaulted;
            // Set `fields[field].default` from `Some(value)`.
            fields[field].default = Some(value);
        }
        Ok(())
    }
    /// Charges source/token/key/value work before recursion or proportional materialization.
    pub(in super::super) fn step(
        &mut self,
        n: u64,
        location: Option<SourceLocation>,
    ) -> Result<(), E> {
        // Reject the input when `self.cancel` is cancelled.
        if self.cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted this compiler
            // pass.
            return Err(fail(codes::CANCELLED, location));
        }
        // Set `self.work` from `self`.
        self.work = self
            .work
            .checked_add(n)
            .ok_or_else(|| fail(codes::LIMIT, location))?;
        // Reject the input when `self.work` exceeds `self.captured.composition_limits().work`.
        if self.work > self.captured.composition_limits().work {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, location));
        }
        Ok(())
    }
    /// Resolves local/import-qualified source declarations without path/URL interpretation.
    /// This lookup resolves source declarations through module aliases; vocabulary
    /// type qualification is handled separately by `ty`. `nominal` selects the
    /// required declaration kind, and external private declarations reject.
    pub(in super::super) fn name(
        &mut self,
        root: &Root,
        alias: Option<&str>,
        name: &str,
        span: ByteSpan,
        nominal: bool,
    ) -> Result<ModuleSymbolIdentity, E> {
        // Compute the module from `root.owner.module().module_name()`.
        let module = root.owner.module().module_name();
        // Account for this unit of work before examining more input.
        self.step(
            (name.len() + alias.map_or(0, str::len)) as u64,
            Some(SourceLocation::new(root.location.source(), span)),
        )?;
        let target = if let Some(alias) = alias {
            self.graph
                .edges()
                .iter()
                .find(|e| e.from() == module && e.alias() == alias)
                .map(graph::Import::target)
                .ok_or_else(|| {
                    fail(
                        codes::INCOMPATIBLE_VALUE,
                        Some(SourceLocation::new(root.location.source(), span)),
                    )
                })?
        } else {
            module
        };
        // Assemble the resolved declaration identity from the following inputs.
        let owner = ModuleSymbolIdentity::new(
            LogicalModuleIdentity::new(retain(text(V1_SOURCE_PROFILE))?, retain(text(target))?),
            retain(text(name))?,
        );
        // Assemble the declaration from the following inputs.
        let declaration = self.roots.get(&owner).ok_or_else(|| {
            fail(
                codes::INCOMPATIBLE_VALUE,
                Some(SourceLocation::new(root.location.source(), span)),
            )
        })?;
        // Reject the input when `nominal` equals `declaration.ty.is_some()`.
        if nominal == declaration.ty.is_some() {
            // Return the corresponding diagnostic because the source value is incompatible with its
            // nominal contract.
            return Err(fail(codes::INCOMPATIBLE_VALUE, Some(root.location)));
        }
        // Reject this case because the requested declaration would expose a private type.
        if target != module && !declaration.public {
            // Return the corresponding diagnostic because the requested declaration would expose a
            // private type.
            return Err(fail(codes::PRIVATE_EXPOSURE, Some(root.location)));
        }
        // Return the completed `owner` to the caller.
        Ok(owner)
    }
    /// Converts parsed type wrappers to exact source/vocabulary nominal owners.
    pub(in super::super) fn ty(&mut self, root: &Root, ty: &TypeExpr) -> Result<T, E> {
        // Account for this unit of work before examining more input.
        self.step(1, Some(root.location))?;
        Ok(match ty {
            TypeExpr::Num => T::Num,
            TypeExpr::String => T::String,
            TypeExpr::Bool => T::Bool,
            TypeExpr::Url => T::Url,
            TypeExpr::Path => T::Path,
            TypeExpr::List(t) => T::List(retain(boxed(self.ty(root, t)?))?),
            TypeExpr::Ref(t) => T::Ref(retain(boxed(self.ty(root, t)?))?),
            TypeExpr::Nullable(t) => T::Nullable(retain(boxed(self.ty(root, t)?))?),
            TypeExpr::Nominal(alias, name, span) => {
                // Source-local aliases disappear here; public types retain canonical exact vocabulary ownership.
                if let Some(v) = alias.as_deref().and_then(|a| {
                    self.captured
                        .vocabulary_for_alias(root.owner.module().module_name(), a)
                }) {
                    // Derive `b` from `self.captured.catalogue()`.
                    let b = self.captured.catalogue();
                    // Check the referenced vocabulary type’s visibility before resolving its nominal owner.
                    let public = b
                        .bundles()
                        .iter()
                        .find(|b| b.identity == *v)
                        .and_then(|b| b.definitions.iter().find(|d| d.name == *name))
                        .is_some_and(|d| d.public);
                    // Check `!public` before entering this path.
                    if !public {
                        return Err(fail(
                            codes::PRIVATE_EXPOSURE,
                            Some(SourceLocation::new(root.location.source(), *span)),
                        ));
                    }
                    T::VocabularyNominal {
                        identity: retain(text(v.identity()))?,
                        version: retain(text(v.version()))?,
                        name: retain(name.try_clone())?,
                    }
                } else {
                    // Use the result of `name` for `owner` and propagate any error.
                    let owner = self.name(root, alias.as_deref(), name, *span, true)?;
                    T::Nominal(owner)
                }
            }
        })
    }
    /// Looks up complete nominal bodies; all alternatives are known before value interpretation.
    pub(in super::super) fn body(&mut self, ty: &T) -> Result<B, E> {
        // Derive `catalogue` from `self.captured.catalogue()`.
        let catalogue = self.captured.catalogue();
        // Derive `body` based on the variant of `ty`.
        let body = match ty {
            T::Nominal(owner) => self
                .source_definition_index(owner)
                .map(|index| &self.definitions[index].definition.body),
            T::VocabularyNominal {
                identity,
                version,
                name,
            } => catalogue
                .bundles()
                .iter()
                .find(|b| b.identity.identity() == identity && b.identity.version() == version)
                .and_then(|b| b.definitions.iter().find(|d| d.name == *name))
                .map(|d| &d.body),
            _ => None,
        }
        .ok_or_else(|| fail(codes::INCOMPATIBLE_VALUE, None))?;
        // Use the result of `body_clone_work` for `work` and propagate any error.
        let work = body_clone_work(body, self.cancel)?;
        // Charge before retaining a recursive copy; repeated nominal use must not amplify unchecked allocation.
        let remaining = self
            .captured
            .composition_limits()
            .work
            .saturating_sub(self.work);
        // Reject the input when `work` exceeds `remaining`.
        if work > remaining {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, None));
        }
        // Unpack the input into `Some(work)` before processing its components.
        let Some(work) = self.work.checked_add(work) else {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, None));
        };
        // Set `self.work` from `work`.
        self.work = work;
        // Copy the owned data through the fallible allocation interface.
        let copied = retain(body.try_clone())?;
        // Account for this unit of work before examining more input.
        self.step(1, None)?;
        // Return the completed `copied` to the caller.
        Ok(copied)
    }
    /// Types exact scalar literals without host numeric or inert-location coercion.
    pub(in super::super) fn scalar(
        &self,
        ty: &T,
        token: &Token,
        location: SourceLocation,
    ) -> Result<V, E> {
        // Select the rule for the current form of `&token.kind`.
        match &token.kind {
            TokenKind::Null => {
                // Check `matches!(ty, T::Nullable(_))` before entering this path.
                if matches!(ty, T::Nullable(_)) {
                    Ok(V::Null)
                } else {
                    // Return the corresponding diagnostic because the source value is incompatible
                    // with its nominal contract.
                    Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)))
                }
            }
            TokenKind::True | TokenKind::False => {
                let inner = if let T::Nullable(inner) = ty {
                    inner.as_ref()
                } else {
                    ty
                };
                // Reject this case because the source value is incompatible with its nominal
                // contract.
                if !matches!(inner, T::Bool) {
                    // Return the corresponding diagnostic because the source value is incompatible
                    // with its nominal contract.
                    return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
                }
                Ok(V::Bool(matches!(token.kind, TokenKind::True)))
            }
            TokenKind::Number(s) => {
                let inner = if let T::Nullable(inner) = ty {
                    inner.as_ref()
                } else {
                    ty
                };
                // Reject this case because the source value is incompatible with its nominal
                // contract.
                if !matches!(inner, T::Num) {
                    // Return the corresponding diagnostic because the source value is incompatible
                    // with its nominal contract.
                    return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
                }
                ExactNumber::from_source(
                    s,
                    self.captured.composition_limits().json.numeric_digits(),
                    self.captured.composition_limits().json.numeric_scale(),
                )
                .map(V::Number)
                .map_err(|_| fail(codes::LIMIT, Some(location)))
            }
            TokenKind::StringLiteral(s) => {
                let inner = if let T::Nullable(inner) = ty {
                    inner.as_ref()
                } else {
                    ty
                };
                // Reject this case because the source value is incompatible with its nominal
                // contract.
                if !matches!(inner, T::String | T::Url | T::Path) {
                    // Return the corresponding diagnostic because the source value is incompatible
                    // with its nominal contract.
                    return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
                }
                Ok(match ty {
                    // Copy the owned data through the fallible allocation interface.
                    T::Url => V::Url(retain(s.value.try_clone())?),
                    T::Path => V::Path(retain(s.value.try_clone())?),
                    T::Nullable(inner) if matches!(**inner, T::Url) => {
                        V::Url(retain(s.value.try_clone())?)
                    }
                    T::Nullable(inner) if matches!(**inner, T::Path) => {
                        V::Path(retain(s.value.try_clone())?)
                    }
                    // Copy the owned data through the fallible allocation interface.
                    _ => V::String(retain(s.value.try_clone())?),
                })
            }
            // Report that the source does not match the required nominal or graph syntax for the
            // `_` case.
            _ => Err(fail(codes::INVALID_SOURCE, Some(location))),
        }
    }
    /// Indexes borrowed object members with charged shifts and fallible storage.
    pub(in super::super) fn record_members<'a>(
        &mut self,
        tokens: &'a [Token],
        location: SourceLocation,
    ) -> Result<BTreeMap<&'a str, &'a [Token]>, E> {
        // Initialize `members` as an empty collection.
        let mut members = BTreeMap::new();
        // Visit each `field` from `split(&tokens[1..tokens.len() - 1])?` in its existing order.
        for field in split(&tokens[1..tokens.len() - 1])? {
            // Match the complete token sequence before reading its required components.
            let [
                Token {
                    kind: TokenKind::Identifier(name),
                    ..
                },
                Token {
                    kind: TokenKind::Colon,
                    ..
                },
                rest @ ..,
                // Set `]` from `field`.
            ] = field
            else {
                // Return the corresponding diagnostic because the source does not match the
                // required nominal or graph syntax.
                return Err(fail(codes::INVALID_SOURCE, Some(location)));
            };
            // Account for this unit of work before examining more input.
            self.step(members.len() as u64 + 1, Some(location))?;
            // Check `members .insert(name.as_str(), rest) .map_err(|_| fail(codes::LIMIT,
            // Some(location)))? .is_some()` before entering this path.
            if members
                .insert(name.as_str(), rest)
                .map_err(|_| fail(codes::LIMIT, Some(location)))?
                .is_some()
            {
                // Return the corresponding diagnostic because the source repeats a member or
                // violates the required member shape.
                return Err(fail(codes::DUPLICATE_MEMBER, Some(location)));
            }
        }
        // Return the completed `members` to the caller.
        Ok(members)
    }

    /// Types a closed contextual record/variant object with complete member checks.
    pub(in super::super) fn record_value(
        &mut self,
        root: &Root,
        ty: &T,
        tokens: &[Token],
        depth: usize,
    ) -> Result<V, E> {
        // Associate the original source identity with the checked byte range.
        let location = SourceLocation::new(root.location.source(), tokens[0].span);
        // Use the result of `record_members` for `members` and propagate any error.
        let members = self.record_members(tokens, location)?;
        // Select the rule for the current form of `self.body(ty)?`.
        match self.body(ty)? {
            B::Record(fields) => {
                // Initialize `value` as an empty collection.
                let mut value = Vec::new();
                // Visit each `(name, tokens)` from `members` in its existing order.
                for (name, tokens) in members {
                    // Use `fields` as the field.
                    let field = fields
                        .iter()
                        .find(|f| f.name == name)
                        .ok_or_else(|| fail(codes::INCOMPATIBLE_VALUE, Some(location)))?;
                    // Use the result of `value` for `v` and propagate any error.
                    let v = self.value(root, &field.ty, tokens, depth + 1)?;
                    // Handle the case where `field.restrictions` differs from
                    // `FieldRestrictions::default()`.
                    if field.restrictions != FieldRestrictions::default() {
                        neutral_vocabulary::composition::check_composition_field_restrictions(
                            field,
                            &v,
                            self.captured.composition_limits(),
                            self.cancel,
                        )
                        .map_err(|e| {
                            // Handle the case where `e` equals `CompositionError::InvalidValue`.
                            if e == CompositionError::InvalidValue {
                                fail(codes::RESTRICTION_VIOLATION, Some(location))
                            } else {
                                contract(&e, Some(location))
                            }
                        })?;
                    }
                    // Reserve capacity before mutating the retained collection.
                    reserve(&mut value, 1)?;
                    // Append the constructed entry to `value`.
                    value.push((retain(text(name))?, Some(v)));
                }
                Ok(V::Record(value))
            }
            B::Variant(alternatives) => {
                // Check `members.len() != 2 || !members.contains_key(profile::TAG) ||
                // !members.contains_key(profile::PAYLOAD)` before entering this path.
                if members.len() != 2
                    || !members.contains_key(profile::TAG)
                    || !members.contains_key(profile::PAYLOAD)
                {
                    // Return the corresponding diagnostic because the source repeats a member or
                    // violates the required member shape.
                    return Err(fail(codes::DUPLICATE_MEMBER, Some(location)));
                }
                // Match the complete token sequence before reading its required components.
                let [
                    Token {
                        kind: TokenKind::StringLiteral(tag),
                        span,
                    },
                    // Set `]` from `members[profile::TAG]`.
                ] = members[profile::TAG]
                else {
                    // Return the corresponding diagnostic because the source does not match the
                    // required nominal or graph syntax.
                    return Err(fail(codes::INVALID_SOURCE, Some(location)));
                };
                // Use `alternatives` as the alternative.
                let alternative = alternatives
                    .iter()
                    .find(|a| a.tag == tag.value)
                    .ok_or_else(|| {
                        fail(
                            codes::UNKNOWN_TAG,
                            Some(SourceLocation::new(root.location.source(), *span)),
                        )
                    })?;
                // Unpack the input into `payload` before processing its components.
                let payload =
                    self.value(root, &alternative.ty, members[profile::PAYLOAD], depth + 1)?;
                Ok(V::Variant {
                    tag: retain(tag.value.try_clone())?,
                    payload: retain(boxed(payload))?,
                })
            }
        }
    }

    /// Parses closed default values and exact selected variant payloads using shared contracts.
    pub(in super::super) fn value(
        &mut self,
        root: &Root,
        ty: &T,
        tokens: &[Token],
        depth: usize,
    ) -> Result<V, E> {
        // Account for this unit of work before examining more input.
        self.step(tokens.len() as u64 + 1, Some(root.location))?;
        // Check `depth as u64 > self.captured.composition_limits().value_depth || depth >
        // PROJECT_MAX_DEPTH` before entering this path.
        if depth as u64 > self.captured.composition_limits().value_depth
            || depth > PROJECT_MAX_DEPTH
        {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, Some(root.location)));
        }
        // Assemble the original source identity and byte span from the following inputs.
        let location = tokens.first().map_or(root.location, |t| {
            SourceLocation::new(root.location.source(), t.span)
        });
        // Reject the input when `tokens` is empty.
        if tokens.is_empty() {
            // Return the corresponding diagnostic because the source does not match the required
            // nominal or graph syntax.
            return Err(fail(codes::INVALID_SOURCE, Some(root.location)));
        }
        // Reject the input when `parse_reference(tokens, 0)` equals `Some(tokens.len())`.
        if parse_reference(tokens, 0) == Some(tokens.len()) {
            // Return the corresponding diagnostic because the source value is incompatible with its
            // nominal contract.
            return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
        }
        // Reject the input when `parse_name(tokens, 0)` equals `Some(tokens.len())`.
        if parse_name(tokens, 0) == Some(tokens.len()) {
            // Return the corresponding diagnostic because the source value is incompatible with its
            // nominal contract.
            return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
        }
        // Check for the `[token]` form before entering this branch.
        if let [token] = tokens
            && matches!(
                token.kind,
                TokenKind::Null
                    | TokenKind::True
                    | TokenKind::False
                    | TokenKind::Number(_)
                    | TokenKind::StringLiteral(_)
            )
        {
            return self.scalar(ty, token, location);
        }
        // Check for the `T::Nullable(inner)` form before entering this branch.
        if let T::Nullable(inner) = ty {
            return self.value(root, inner, tokens, depth);
        }
        // Check `matches!(tokens[0].kind, TokenKind::OpenBracket) && matches!(` before entering
        // this path.
        if matches!(tokens[0].kind, TokenKind::OpenBracket)
            && matches!(
                tokens.last().map(|t| &t.kind),
                Some(TokenKind::CloseBracket)
            )
        {
            // Unpack the input into `T::List(inner)` before processing its components.
            let T::List(inner) = ty else {
                // Return the corresponding diagnostic because the source value is incompatible with
                // its nominal contract.
                return Err(fail(codes::INCOMPATIBLE_VALUE, Some(location)));
            };
            // Initialize `values` as an empty collection.
            let mut values = Vec::new();
            // Visit each `item` from `split(&tokens[1..tokens.len() - 1])?` in its existing order.
            for item in split(&tokens[1..tokens.len() - 1])? {
                // Reserve capacity before mutating the retained collection.
                reserve(&mut values, 1)?;
                // Append the constructed entry to `values`.
                values.push(self.value(root, inner, item, depth + 1)?);
            }
            return Ok(V::List(values));
        }
        if matches!(tokens[0].kind, TokenKind::OpenBrace)
            && matches!(tokens.last().map(|t| &t.kind), Some(TokenKind::CloseBrace))
        {
            return self.record_value(root, ty, tokens, depth);
        }
        // Return the corresponding diagnostic because the source does not match the required
        // nominal or graph syntax.
        Err(fail(codes::INVALID_SOURCE, Some(location)))
    }
}

/// Counts stable owner text before retaining a copied reference key.
fn symbol_work(owner: &ModuleSymbolIdentity) -> u64 {
    (owner.module().language_behavior_version().len()
        + owner.module().module_name().len()
        + owner.declaration_name().len()) as u64
        + 1
}

/// Bounds recursive value copies iteratively before reuse/default expansion can allocate them.
/// Counts owned descendants without following reference targets; caller work policy
/// still applies when the actual copy/materialization is performed.
fn value_clone_work<R>(
    value: &CompositionValue<R>,
    cancel: &CancellationToken,
    reference: impl Fn(&R) -> u64,
) -> Result<u64, E> {
    // Reject the input when `cancel` is cancelled.
    if cancel.is_cancelled() {
        // Return the corresponding diagnostic because cancellation interrupted this compiler pass.
        return Err(fail(codes::CANCELLED, None));
    }
    // Initialize the accumulated or remaining work allowance to `0_u64` before inspection begins.
    let mut work = 0_u64;
    // Initialize `stack` as an empty collection.
    let mut stack = Vec::new();
    // Reserve capacity before mutating the retained collection.
    reserve(&mut stack, 1)?;
    // Append `value` to `stack` in the current order.
    stack.push(value);
    // Use the value under construction or inspection when `stack.pop()` supplies it.
    while let Some(value) = stack.pop() {
        // Reject the input when `cancel` is cancelled.
        if cancel.is_cancelled() {
            // Return the corresponding diagnostic because cancellation interrupted this compiler
            // pass.
            return Err(fail(codes::CANCELLED, None));
        }
        // Derive `extra` based on the variant of `value`.
        let extra = match value {
            CompositionValue::Number(n) => n.coefficient().len() as u64,
            CompositionValue::String(s) | CompositionValue::Url(s) | CompositionValue::Path(s) => {
                s.len() as u64
            }
            CompositionValue::Reference(target) => reference(target),
            CompositionValue::List(items) => {
                stack
                    .try_retain(items.len())
                    .map_err(|_| fail(codes::LIMIT, None))?;
                // Append the selected entries to `stack` in their existing order.
                stack.extend(items);
                items.len() as u64
            }
            CompositionValue::Record(fields) => {
                stack
                    .try_retain(fields.len())
                    .map_err(|_| fail(codes::LIMIT, None))?;
                // Initialize the byte buffer for this step to `0_u64` before inspection begins.
                let mut bytes = 0_u64;
                // Visit each `(name, value)` from `fields` in its existing order.
                for (name, value) in fields {
                    // Unpack the input into `Some(next)` before processing its components.
                    let Some(next) = bytes.checked_add(name.len() as u64 + 1) else {
                        // Return the corresponding diagnostic because the current pass exceeded its
                        // resource allowance.
                        return Err(fail(codes::LIMIT, None));
                    };
                    // Set `bytes` from `next`.
                    bytes = next;
                    // Use the value under construction or inspection when `value` supplies it.
                    if let Some(value) = value {
                        // Append `value` to `stack` in the current order.
                        stack.push(value);
                    }
                }
                bytes
            }
            CompositionValue::Variant { tag, payload } => {
                // Reserve capacity before mutating the retained collection.
                reserve(&mut stack, 1)?;
                // Append `payload` to `stack` in the current order.
                stack.push(payload);
                tag.len() as u64
            }
            CompositionValue::Null | CompositionValue::Bool(_) => 0,
        };
        // Unpack the input into `Some(next)` before processing its components.
        let Some(next) = work.checked_add(extra).and_then(|n| n.checked_add(1)) else {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, None));
        };
        // Set `work` from `next`.
        work = next;
        // Reject the input when `work` exceeds `profile::MAX_ITEMS`.
        if work > profile::MAX_ITEMS {
            // Return the corresponding diagnostic because the current pass exceeded its resource
            // allowance.
            return Err(fail(codes::LIMIT, None));
        }
    }
    // Return the completed `work` to the caller.
    Ok(work)
}

/// Accounts for wrapper depth and all nominal owner text before cloning a type.
fn type_clone_work(mut ty: &T) -> u64 {
    // Set the starting accumulated or remaining work allowance before traversing the input.
    let mut work = 1;
    // Repeat until a branch reaches the completion or failure condition.
    loop {
        // Select the rule for the current form of `ty`.
        match ty {
            T::List(inner) | T::Ref(inner) | T::Nullable(inner) => {
                // Accumulate the current change in the accumulated or remaining work allowance.
                work += 1;
                // Set `ty` from `inner`.
                ty = inner;
            }
            T::Nominal(owner) => return work + symbol_work(owner),
            T::VocabularyNominal {
                identity,
                version,
                name,
            } => return work + (identity.len() + version.len() + name.len()) as u64,
            _ => return work,
        }
    }
}

/// Charges copied contract members, choices and defaults independently of later materialization.
fn body_clone_work(body: &B, cancel: &CancellationToken) -> Result<u64, E> {
    // Set the starting accumulated or remaining work allowance before traversing the input.
    let mut work = 1_u64;
    // Select the rule for the current form of `body`.
    match body {
        B::Record(fields) => {
            // Visit each `field` from `fields` in its existing order.
            for field in fields {
                // Unpack the input into `Some(next)` before processing its components.
                let Some(next) =
                    // Report an exceeded limit instead of allowing the accumulated count to
                    // overflow.
                    work.checked_add(field.name.len() as u64 + type_clone_work(&field.ty) + 1)
                else {
                    // Return the corresponding diagnostic because the current pass exceeded its
                    // resource allowance.
                    return Err(fail(codes::LIMIT, None));
                };
                // Set `work` from `next`.
                work = next;
                // Visit each `value` from `field` in its existing order.
                for value in field
                    .default
                    .iter()
                    .chain(field.restrictions.choices.iter().flatten())
                {
                    // Unpack the input into `Some(next)` before processing its components.
                    let Some(next) =
                        // Report an exceeded limit instead of allowing the accumulated count to
                        // overflow.
                        work.checked_add(value_clone_work(value, cancel, |never| match *never {})?)
                    else {
                        // Return the corresponding diagnostic because the current pass exceeded its
                        // resource allowance.
                        return Err(fail(codes::LIMIT, None));
                    };
                    // Set `work` from `next`.
                    work = next;
                }
                // Visit each `bound` from `[&field.restrictions.minimum,
                // &field.restrictions.maximum]` in its existing order.
                for bound in [&field.restrictions.minimum, &field.restrictions.maximum]
                    .into_iter()
                    .flatten()
                {
                    // Unpack the input into `Some(next)` before processing its components.
                    let Some(next) = work.checked_add(bound.coefficient().len() as u64) else {
                        // Return the corresponding diagnostic because the current pass exceeded its
                        // resource allowance.
                        return Err(fail(codes::LIMIT, None));
                    };
                    // Set `work` from `next`.
                    work = next;
                }
            }
        }
        B::Variant(alternatives) => {
            // Visit each `alternative` from `alternatives` in its existing order.
            for alternative in alternatives {
                // Unpack the input into `Some(next)` before processing its components.
                let Some(next) = work.checked_add(
                    alternative.tag.len() as u64 + type_clone_work(&alternative.ty) + 1,
                ) else {
                    // Return the corresponding diagnostic because the current pass exceeded its
                    // resource allowance.
                    return Err(fail(codes::LIMIT, None));
                };
                // Set `work` from `next`.
                work = next;
            }
        }
    }
    // Return the completed `work` to the caller.
    Ok(work)
}

/// Converts parser-produced closed values while making identity references unrepresentable.
pub(in super::super) fn closed(v: V) -> Result<ClosedValue, E> {
    Ok(match v {
        V::Number(n) => CompositionValue::Number(n),
        V::String(s) => CompositionValue::String(s),
        V::Bool(b) => CompositionValue::Bool(b),
        V::Url(s) => CompositionValue::Url(s),
        V::Path(s) => CompositionValue::Path(s),
        V::Null => CompositionValue::Null,
        // Report that the source value is incompatible with its nominal contract for the
        // `V::Reference(_)` case.
        V::Reference(_) => return Err(fail(codes::INCOMPATIBLE_VALUE, None)),
        V::List(vs) => {
            // Accumulate the result locally before handing it to the caller.
            let mut result = Vec::new();
            // Reserve capacity before mutating the retained collection.
            reserve(&mut result, vs.len())?;
            // Visit each `v` from `vs` in its existing order.
            for v in vs {
                // Append the constructed entry to `result`.
                result.push(closed(v)?);
            }
            CompositionValue::List(result)
        }
        V::Record(fs) => {
            // Accumulate the result locally before handing it to the caller.
            let mut result = Vec::new();
            // Reserve capacity before mutating the retained collection.
            reserve(&mut result, fs.len())?;
            // Visit each `(n, v)` from `fs` in its existing order.
            for (n, v) in fs {
                // Append the constructed entry to `result`.
                result.push((n, v.map(closed).transpose()?));
            }
            CompositionValue::Record(result)
        }
        V::Variant { tag, payload } => CompositionValue::Variant {
            tag,
            payload: retain(boxed(closed(*payload)?))?,
        },
    })
}

#[cfg(test)]
#[path = "../../../../tests/nominal/resolver.rs"]
// Connect the tests module to this compiler stage.
mod tests;
