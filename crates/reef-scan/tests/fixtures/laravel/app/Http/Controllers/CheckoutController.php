<?php

namespace App\Http\Controllers;

use Illuminate\Support\Facades\Lang;

class CheckoutController
{
    public function store(string $code, int $count)
    {
        $title = __('checkout.title');
        $error = __('errors.' . $code);
        $named = trans("errors.{$code}.detail");
        $items = trans_choice('checkout.items', $count, ['count' => $count]);
        $known = Lang::has('checkout.paid') ? Lang::get('checkout.paid') : null;
        $either = __($count > 1 ? 'checkout.many' : 'checkout.one');
        $sentence = __('Thank you for your order');
        $joined = __('checkout' . '.joined');
        $unknown = __($code);
        $none = __();
        $empty = __('');

        // __('checkout.commented') is a comment, and no usage.
        return \Illuminate\Support\Facades\Lang::choice('checkout.lines', 2);
    }
}
