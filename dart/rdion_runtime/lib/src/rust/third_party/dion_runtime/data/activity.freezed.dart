// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'activity.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// dart format off
T _$identity<T>(T value) => value;

/// @nodoc
mixin _$EntryActivity {
  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType && other is EntryActivity);
  }

  @override
  int get hashCode => runtimeType.hashCode;

  @override
  String toString() {
    return 'EntryActivity()';
  }
}

/// @nodoc
class $EntryActivityCopyWith<$Res> {
  $EntryActivityCopyWith(EntryActivity _, $Res Function(EntryActivity) __);
}

/// Adds pattern-matching-related methods to [EntryActivity].
extension EntryActivityPatterns on EntryActivity {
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
    TResult Function(EntryActivity_EpisodeActivity value)? episodeActivity,
    TResult Function(EntryActivity_RatingActivity value)? ratingActivity,
    TResult Function(EntryActivity_NoteActivity value)? noteActivity,
    TResult Function(EntryActivity_StatusActivity value)? statusActivity,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity() when episodeActivity != null:
        return episodeActivity(_that);
      case EntryActivity_RatingActivity() when ratingActivity != null:
        return ratingActivity(_that);
      case EntryActivity_NoteActivity() when noteActivity != null:
        return noteActivity(_that);
      case EntryActivity_StatusActivity() when statusActivity != null:
        return statusActivity(_that);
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
    required TResult Function(EntryActivity_EpisodeActivity value)
        episodeActivity,
    required TResult Function(EntryActivity_RatingActivity value)
        ratingActivity,
    required TResult Function(EntryActivity_NoteActivity value) noteActivity,
    required TResult Function(EntryActivity_StatusActivity value)
        statusActivity,
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity():
        return episodeActivity(_that);
      case EntryActivity_RatingActivity():
        return ratingActivity(_that);
      case EntryActivity_NoteActivity():
        return noteActivity(_that);
      case EntryActivity_StatusActivity():
        return statusActivity(_that);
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
    TResult? Function(EntryActivity_EpisodeActivity value)? episodeActivity,
    TResult? Function(EntryActivity_RatingActivity value)? ratingActivity,
    TResult? Function(EntryActivity_NoteActivity value)? noteActivity,
    TResult? Function(EntryActivity_StatusActivity value)? statusActivity,
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity() when episodeActivity != null:
        return episodeActivity(_that);
      case EntryActivity_RatingActivity() when ratingActivity != null:
        return ratingActivity(_that);
      case EntryActivity_NoteActivity() when noteActivity != null:
        return noteActivity(_that);
      case EntryActivity_StatusActivity() when statusActivity != null:
        return statusActivity(_that);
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
    TResult Function(int progress)? episodeActivity,
    TResult Function(double? rating)? ratingActivity,
    TResult Function(String? note)? noteActivity,
    TResult Function(TrackStatus? status)? statusActivity,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity() when episodeActivity != null:
        return episodeActivity(_that.progress);
      case EntryActivity_RatingActivity() when ratingActivity != null:
        return ratingActivity(_that.rating);
      case EntryActivity_NoteActivity() when noteActivity != null:
        return noteActivity(_that.note);
      case EntryActivity_StatusActivity() when statusActivity != null:
        return statusActivity(_that.status);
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
    required TResult Function(int progress) episodeActivity,
    required TResult Function(double? rating) ratingActivity,
    required TResult Function(String? note) noteActivity,
    required TResult Function(TrackStatus? status) statusActivity,
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity():
        return episodeActivity(_that.progress);
      case EntryActivity_RatingActivity():
        return ratingActivity(_that.rating);
      case EntryActivity_NoteActivity():
        return noteActivity(_that.note);
      case EntryActivity_StatusActivity():
        return statusActivity(_that.status);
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
    TResult? Function(int progress)? episodeActivity,
    TResult? Function(double? rating)? ratingActivity,
    TResult? Function(String? note)? noteActivity,
    TResult? Function(TrackStatus? status)? statusActivity,
  }) {
    final _that = this;
    switch (_that) {
      case EntryActivity_EpisodeActivity() when episodeActivity != null:
        return episodeActivity(_that.progress);
      case EntryActivity_RatingActivity() when ratingActivity != null:
        return ratingActivity(_that.rating);
      case EntryActivity_NoteActivity() when noteActivity != null:
        return noteActivity(_that.note);
      case EntryActivity_StatusActivity() when statusActivity != null:
        return statusActivity(_that.status);
      case _:
        return null;
    }
  }
}

/// @nodoc

class EntryActivity_EpisodeActivity extends EntryActivity {
  const EntryActivity_EpisodeActivity({required this.progress}) : super._();

  final int progress;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $EntryActivity_EpisodeActivityCopyWith<EntryActivity_EpisodeActivity>
      get copyWith => _$EntryActivity_EpisodeActivityCopyWithImpl<
          EntryActivity_EpisodeActivity>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is EntryActivity_EpisodeActivity &&
            (identical(other.progress, progress) ||
                other.progress == progress));
  }

  @override
  int get hashCode => Object.hash(runtimeType, progress);

  @override
  String toString() {
    return 'EntryActivity.episodeActivity(progress: $progress)';
  }
}

/// @nodoc
abstract mixin class $EntryActivity_EpisodeActivityCopyWith<$Res>
    implements $EntryActivityCopyWith<$Res> {
  factory $EntryActivity_EpisodeActivityCopyWith(
          EntryActivity_EpisodeActivity value,
          $Res Function(EntryActivity_EpisodeActivity) _then) =
      _$EntryActivity_EpisodeActivityCopyWithImpl;
  @useResult
  $Res call({int progress});
}

/// @nodoc
class _$EntryActivity_EpisodeActivityCopyWithImpl<$Res>
    implements $EntryActivity_EpisodeActivityCopyWith<$Res> {
  _$EntryActivity_EpisodeActivityCopyWithImpl(this._self, this._then);

  final EntryActivity_EpisodeActivity _self;
  final $Res Function(EntryActivity_EpisodeActivity) _then;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  $Res call({
    Object? progress = null,
  }) {
    return _then(EntryActivity_EpisodeActivity(
      progress: null == progress
          ? _self.progress
          : progress // ignore: cast_nullable_to_non_nullable
              as int,
    ));
  }
}

/// @nodoc

class EntryActivity_RatingActivity extends EntryActivity {
  const EntryActivity_RatingActivity({this.rating}) : super._();

  final double? rating;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $EntryActivity_RatingActivityCopyWith<EntryActivity_RatingActivity>
      get copyWith => _$EntryActivity_RatingActivityCopyWithImpl<
          EntryActivity_RatingActivity>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is EntryActivity_RatingActivity &&
            (identical(other.rating, rating) || other.rating == rating));
  }

  @override
  int get hashCode => Object.hash(runtimeType, rating);

  @override
  String toString() {
    return 'EntryActivity.ratingActivity(rating: $rating)';
  }
}

/// @nodoc
abstract mixin class $EntryActivity_RatingActivityCopyWith<$Res>
    implements $EntryActivityCopyWith<$Res> {
  factory $EntryActivity_RatingActivityCopyWith(
          EntryActivity_RatingActivity value,
          $Res Function(EntryActivity_RatingActivity) _then) =
      _$EntryActivity_RatingActivityCopyWithImpl;
  @useResult
  $Res call({double? rating});
}

/// @nodoc
class _$EntryActivity_RatingActivityCopyWithImpl<$Res>
    implements $EntryActivity_RatingActivityCopyWith<$Res> {
  _$EntryActivity_RatingActivityCopyWithImpl(this._self, this._then);

  final EntryActivity_RatingActivity _self;
  final $Res Function(EntryActivity_RatingActivity) _then;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  $Res call({
    Object? rating = freezed,
  }) {
    return _then(EntryActivity_RatingActivity(
      rating: freezed == rating
          ? _self.rating
          : rating // ignore: cast_nullable_to_non_nullable
              as double?,
    ));
  }
}

/// @nodoc

class EntryActivity_NoteActivity extends EntryActivity {
  const EntryActivity_NoteActivity({this.note}) : super._();

  final String? note;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $EntryActivity_NoteActivityCopyWith<EntryActivity_NoteActivity>
      get copyWith =>
          _$EntryActivity_NoteActivityCopyWithImpl<EntryActivity_NoteActivity>(
              this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is EntryActivity_NoteActivity &&
            (identical(other.note, note) || other.note == note));
  }

  @override
  int get hashCode => Object.hash(runtimeType, note);

  @override
  String toString() {
    return 'EntryActivity.noteActivity(note: $note)';
  }
}

/// @nodoc
abstract mixin class $EntryActivity_NoteActivityCopyWith<$Res>
    implements $EntryActivityCopyWith<$Res> {
  factory $EntryActivity_NoteActivityCopyWith(EntryActivity_NoteActivity value,
          $Res Function(EntryActivity_NoteActivity) _then) =
      _$EntryActivity_NoteActivityCopyWithImpl;
  @useResult
  $Res call({String? note});
}

/// @nodoc
class _$EntryActivity_NoteActivityCopyWithImpl<$Res>
    implements $EntryActivity_NoteActivityCopyWith<$Res> {
  _$EntryActivity_NoteActivityCopyWithImpl(this._self, this._then);

  final EntryActivity_NoteActivity _self;
  final $Res Function(EntryActivity_NoteActivity) _then;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  $Res call({
    Object? note = freezed,
  }) {
    return _then(EntryActivity_NoteActivity(
      note: freezed == note
          ? _self.note
          : note // ignore: cast_nullable_to_non_nullable
              as String?,
    ));
  }
}

/// @nodoc

class EntryActivity_StatusActivity extends EntryActivity {
  const EntryActivity_StatusActivity({this.status}) : super._();

  final TrackStatus? status;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $EntryActivity_StatusActivityCopyWith<EntryActivity_StatusActivity>
      get copyWith => _$EntryActivity_StatusActivityCopyWithImpl<
          EntryActivity_StatusActivity>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is EntryActivity_StatusActivity &&
            (identical(other.status, status) || other.status == status));
  }

  @override
  int get hashCode => Object.hash(runtimeType, status);

  @override
  String toString() {
    return 'EntryActivity.statusActivity(status: $status)';
  }
}

/// @nodoc
abstract mixin class $EntryActivity_StatusActivityCopyWith<$Res>
    implements $EntryActivityCopyWith<$Res> {
  factory $EntryActivity_StatusActivityCopyWith(
          EntryActivity_StatusActivity value,
          $Res Function(EntryActivity_StatusActivity) _then) =
      _$EntryActivity_StatusActivityCopyWithImpl;
  @useResult
  $Res call({TrackStatus? status});
}

/// @nodoc
class _$EntryActivity_StatusActivityCopyWithImpl<$Res>
    implements $EntryActivity_StatusActivityCopyWith<$Res> {
  _$EntryActivity_StatusActivityCopyWithImpl(this._self, this._then);

  final EntryActivity_StatusActivity _self;
  final $Res Function(EntryActivity_StatusActivity) _then;

  /// Create a copy of EntryActivity
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  $Res call({
    Object? status = freezed,
  }) {
    return _then(EntryActivity_StatusActivity(
      status: freezed == status
          ? _self.status
          : status // ignore: cast_nullable_to_non_nullable
              as TrackStatus?,
    ));
  }
}

// dart format on
