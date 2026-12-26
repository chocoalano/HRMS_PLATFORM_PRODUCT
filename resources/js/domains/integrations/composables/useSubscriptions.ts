import { useForm } from '@inertiajs/vue3';
import { reactive, ref } from 'vue';

import { integrationsRoutes } from '../api/routes';
import { secretProblem, secretValue, subscriptionProblems } from '../schemas/subscription';
import type { SecretMode, SecretRules, Subscription } from '../types';

type Problems = Partial<Record<'name' | 'url' | 'patterns' | 'everything' | 'secret', string>>;

/** A subscription to register, or the one at hand to change. The secret is taken only when it is registered. */
export function useSubscriptionForm(tenant: string, rules: SecretRules, subscription: Subscription | null) {
    const form = useForm({
        tenant,
        name: subscription?.name ?? '',
        url: subscription?.url ?? '',
        patterns: [...(subscription?.patterns ?? [])],
    });
    const secret = reactive<{ mode: SecretMode; text: string }>({ mode: 'sealed', text: '' });
    /** That everything may leave, said in words, which `*` needs. */
    const confirmed = ref(false);
    const problems = ref<Problems>({});

    function save(done?: () => void) {
        const found: Problems = subscriptionProblems(
            { name: form.name, url: form.url, patterns: form.patterns, confirmed: confirmed.value },
            rules,
        );
        const secretFound = subscription ? null : secretProblem(secret.mode, secret.text, rules);
        if (secretFound) found.secret = secretFound;
        problems.value = found;
        if (Object.keys(found).length > 0) return;

        const everything = form.patterns.includes('*') && confirmed.value;
        const visit = {
            preserveScroll: true,
            onSuccess: () => {
                secret.text = '';
                done?.();
            },
        };
        form.transform((data) => ({
            tenant: data.tenant,
            name: data.name.trim(),
            url: data.url.trim(),
            patterns: data.patterns,
            everything,
            ...(subscription ? {} : { secret: secretValue(secret.mode, secret.text) }),
        }));
        if (subscription) form.put(integrationsRoutes.subscription(subscription.id), visit);
        else form.post(integrationsRoutes.subscriptions, visit);
    }

    return { form, secret, confirmed, problems, save };
}

/** Switching a subscription on, which is a post to its activation, or off, which is a delete of it. */
export function useSubscriptionSwitch(tenant: string) {
    const form = useForm({ tenant });
    const set = (id: number, active: boolean) => {
        const visit = { preserveScroll: true };
        if (active) form.post(integrationsRoutes.activation(id), visit);
        else form.delete(integrationsRoutes.activation(id), visit);
    };

    return { form, set };
}

/** A new secret for a subscription; the old one signs beside it for a day. */
export function useSecretRotation(tenant: string, rules: SecretRules) {
    const form = useForm({ tenant, secret: '' });
    const secret = reactive<{ mode: SecretMode; text: string }>({ mode: 'sealed', text: '' });
    const problem = ref<string | null>(null);

    function rotate(id: number, done?: () => void) {
        problem.value = secretProblem(secret.mode, secret.text, rules);
        if (problem.value) return;
        form.secret = secretValue(secret.mode, secret.text);
        form.put(integrationsRoutes.subscriptionSecret(id), {
            preserveScroll: true,
            onSuccess: () => {
                secret.text = '';
                form.reset('secret');
                done?.();
            },
        });
    }

    return { form, secret, problem, rotate };
}
