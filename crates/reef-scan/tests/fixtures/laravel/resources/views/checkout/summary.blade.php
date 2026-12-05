{{-- __('checkout.hidden') is a comment --}}
<h1>{{ __('checkout.title') }}</h1>
<p>{!! __('checkout.intro', ['name' => $user->name]) !!}</p>
<p>@lang('checkout.lang')</p>
<p>@choice('checkout.items', $count)</p>
<p>Write to support@example.com, or @@lang('checkout.escaped').</p>
<p>@{{ $t('vue.raw') }}</p>
@section('title', __('checkout.section'))
@foreach ($steps as $step)
    <li>{{ __("checkout.steps.{$step}") }}</li>
@endforeach
@if ($paid)
    <x-alert :title="__('checkout.paid')" type="success" ::class="open" />
@endif
@php
    $label = trans('checkout.label');
@endphp
<?php echo __('checkout.raw'); ?>
@verbatim
    {{ __('checkout.verbatim') }}
@endverbatim
<style>
    @media (max-width: 600px) { h1 { font-size: 1rem; } }
</style>
