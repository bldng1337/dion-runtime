// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'library.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// dart format off
T _$identity<T>(T value) => value;

/// @nodoc
mixin _$ImportResult {
  EntryId get id;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ImportResultCopyWith<ImportResult> get copyWith =>
      _$ImportResultCopyWithImpl<ImportResult>(
          this as ImportResult, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ImportResult &&
            (identical(other.id, id) || other.id == id));
  }

  @override
  int get hashCode => Object.hash(runtimeType, id);

  @override
  String toString() {
    return 'ImportResult(id: $id)';
  }
}

/// @nodoc
abstract mixin class $ImportResultCopyWith<$Res> {
  factory $ImportResultCopyWith(
          ImportResult value, $Res Function(ImportResult) _then) =
      _$ImportResultCopyWithImpl;
  @useResult
  $Res call({EntryId id});
}

/// @nodoc
class _$ImportResultCopyWithImpl<$Res> implements $ImportResultCopyWith<$Res> {
  _$ImportResultCopyWithImpl(this._self, this._then);

  final ImportResult _self;
  final $Res Function(ImportResult) _then;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  @override
  $Res call({
    Object? id = null,
  }) {
    return _then(_self.copyWith(
      id: null == id
          ? _self.id
          : id // ignore: cast_nullable_to_non_nullable
              as EntryId,
    ));
  }
}

/// Adds pattern-matching-related methods to [ImportResult].
extension ImportResultPatterns on ImportResult {
  /// A variant of `map` that fallback to returning `orElse`.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case _:
  ///     return orElse();
  /// }
  /// ```

  @optionalTypeArgs
  TResult maybeMap<TResult extends Object?>({
    TResult Function(ImportResult_Added value)? added,
    TResult Function(ImportResult_Exists value)? exists,
    TResult Function(ImportResult_Failed value)? failed,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added() when added != null:
        return added(_that);
      case ImportResult_Exists() when exists != null:
        return exists(_that);
      case ImportResult_Failed() when failed != null:
        return failed(_that);
      case _:
        return orElse();
    }
  }

  /// A `switch`-like method, using callbacks.
  ///
  /// Callbacks receives the raw object, upcasted.
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case final Subclass2 value:
  ///     return ...;
  /// }
  /// ```

  @optionalTypeArgs
  TResult map<TResult extends Object?>({
    required TResult Function(ImportResult_Added value) added,
    required TResult Function(ImportResult_Exists value) exists,
    required TResult Function(ImportResult_Failed value) failed,
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added():
        return added(_that);
      case ImportResult_Exists():
        return exists(_that);
      case ImportResult_Failed():
        return failed(_that);
    }
  }

  /// A variant of `map` that fallback to returning `null`.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case _:
  ///     return null;
  /// }
  /// ```

  @optionalTypeArgs
  TResult? mapOrNull<TResult extends Object?>({
    TResult? Function(ImportResult_Added value)? added,
    TResult? Function(ImportResult_Exists value)? exists,
    TResult? Function(ImportResult_Failed value)? failed,
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added() when added != null:
        return added(_that);
      case ImportResult_Exists() when exists != null:
        return exists(_that);
      case ImportResult_Failed() when failed != null:
        return failed(_that);
      case _:
        return null;
    }
  }

  /// A variant of `when` that fallback to an `orElse` callback.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case _:
  ///     return orElse();
  /// }
  /// ```

  @optionalTypeArgs
  TResult maybeWhen<TResult extends Object?>({
    TResult Function(EntryId id)? added,
    TResult Function(EntryId id)? exists,
    TResult Function(EntryId id, String error)? failed,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added() when added != null:
        return added(_that.id);
      case ImportResult_Exists() when exists != null:
        return exists(_that.id);
      case ImportResult_Failed() when failed != null:
        return failed(_that.id, _that.error);
      case _:
        return orElse();
    }
  }

  /// A `switch`-like method, using callbacks.
  ///
  /// As opposed to `map`, this offers destructuring.
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case Subclass2(:final field2):
  ///     return ...;
  /// }
  /// ```

  @optionalTypeArgs
  TResult when<TResult extends Object?>({
    required TResult Function(EntryId id) added,
    required TResult Function(EntryId id) exists,
    required TResult Function(EntryId id, String error) failed,
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added():
        return added(_that.id);
      case ImportResult_Exists():
        return exists(_that.id);
      case ImportResult_Failed():
        return failed(_that.id, _that.error);
    }
  }

  /// A variant of `when` that fallback to returning `null`
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case _:
  ///     return null;
  /// }
  /// ```

  @optionalTypeArgs
  TResult? whenOrNull<TResult extends Object?>({
    TResult? Function(EntryId id)? added,
    TResult? Function(EntryId id)? exists,
    TResult? Function(EntryId id, String error)? failed,
  }) {
    final _that = this;
    switch (_that) {
      case ImportResult_Added() when added != null:
        return added(_that.id);
      case ImportResult_Exists() when exists != null:
        return exists(_that.id);
      case ImportResult_Failed() when failed != null:
        return failed(_that.id, _that.error);
      case _:
        return null;
    }
  }
}

/// @nodoc

class ImportResult_Added extends ImportResult {
  const ImportResult_Added({required this.id}) : super._();

  @override
  final EntryId id;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ImportResult_AddedCopyWith<ImportResult_Added> get copyWith =>
      _$ImportResult_AddedCopyWithImpl<ImportResult_Added>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ImportResult_Added &&
            (identical(other.id, id) || other.id == id));
  }

  @override
  int get hashCode => Object.hash(runtimeType, id);

  @override
  String toString() {
    return 'ImportResult.added(id: $id)';
  }
}

/// @nodoc
abstract mixin class $ImportResult_AddedCopyWith<$Res>
    implements $ImportResultCopyWith<$Res> {
  factory $ImportResult_AddedCopyWith(
          ImportResult_Added value, $Res Function(ImportResult_Added) _then) =
      _$ImportResult_AddedCopyWithImpl;
  @override
  @useResult
  $Res call({EntryId id});
}

/// @nodoc
class _$ImportResult_AddedCopyWithImpl<$Res>
    implements $ImportResult_AddedCopyWith<$Res> {
  _$ImportResult_AddedCopyWithImpl(this._self, this._then);

  final ImportResult_Added _self;
  final $Res Function(ImportResult_Added) _then;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? id = null,
  }) {
    return _then(ImportResult_Added(
      id: null == id
          ? _self.id
          : id // ignore: cast_nullable_to_non_nullable
              as EntryId,
    ));
  }
}

/// @nodoc

class ImportResult_Exists extends ImportResult {
  const ImportResult_Exists({required this.id}) : super._();

  @override
  final EntryId id;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ImportResult_ExistsCopyWith<ImportResult_Exists> get copyWith =>
      _$ImportResult_ExistsCopyWithImpl<ImportResult_Exists>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ImportResult_Exists &&
            (identical(other.id, id) || other.id == id));
  }

  @override
  int get hashCode => Object.hash(runtimeType, id);

  @override
  String toString() {
    return 'ImportResult.exists(id: $id)';
  }
}

/// @nodoc
abstract mixin class $ImportResult_ExistsCopyWith<$Res>
    implements $ImportResultCopyWith<$Res> {
  factory $ImportResult_ExistsCopyWith(
          ImportResult_Exists value, $Res Function(ImportResult_Exists) _then) =
      _$ImportResult_ExistsCopyWithImpl;
  @override
  @useResult
  $Res call({EntryId id});
}

/// @nodoc
class _$ImportResult_ExistsCopyWithImpl<$Res>
    implements $ImportResult_ExistsCopyWith<$Res> {
  _$ImportResult_ExistsCopyWithImpl(this._self, this._then);

  final ImportResult_Exists _self;
  final $Res Function(ImportResult_Exists) _then;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? id = null,
  }) {
    return _then(ImportResult_Exists(
      id: null == id
          ? _self.id
          : id // ignore: cast_nullable_to_non_nullable
              as EntryId,
    ));
  }
}

/// @nodoc

class ImportResult_Failed extends ImportResult {
  const ImportResult_Failed({required this.id, required this.error})
      : super._();

  @override
  final EntryId id;
  final String error;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ImportResult_FailedCopyWith<ImportResult_Failed> get copyWith =>
      _$ImportResult_FailedCopyWithImpl<ImportResult_Failed>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ImportResult_Failed &&
            (identical(other.id, id) || other.id == id) &&
            (identical(other.error, error) || other.error == error));
  }

  @override
  int get hashCode => Object.hash(runtimeType, id, error);

  @override
  String toString() {
    return 'ImportResult.failed(id: $id, error: $error)';
  }
}

/// @nodoc
abstract mixin class $ImportResult_FailedCopyWith<$Res>
    implements $ImportResultCopyWith<$Res> {
  factory $ImportResult_FailedCopyWith(
          ImportResult_Failed value, $Res Function(ImportResult_Failed) _then) =
      _$ImportResult_FailedCopyWithImpl;
  @override
  @useResult
  $Res call({EntryId id, String error});
}

/// @nodoc
class _$ImportResult_FailedCopyWithImpl<$Res>
    implements $ImportResult_FailedCopyWith<$Res> {
  _$ImportResult_FailedCopyWithImpl(this._self, this._then);

  final ImportResult_Failed _self;
  final $Res Function(ImportResult_Failed) _then;

  /// Create a copy of ImportResult
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? id = null,
    Object? error = null,
  }) {
    return _then(ImportResult_Failed(
      id: null == id
          ? _self.id
          : id // ignore: cast_nullable_to_non_nullable
              as EntryId,
      error: null == error
          ? _self.error
          : error // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

// dart format on
