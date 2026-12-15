<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { ChevronsUpDownIcon, LogOutIcon, UserRoundIcon } from '@lucide/vue';
import { computed, useTemplateRef } from 'vue';

import { Avatar, AvatarFallback } from '@/shared/components/ui/avatar';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/shared/components/ui/dropdown-menu';
import { SidebarMenu, SidebarMenuButton, SidebarMenuItem } from '@/shared/components/ui/sidebar';
import { useCsrfToken } from '@/shared/composables/useCsrfToken';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { initials } from '@/shared/lib/utils';

const page = usePage();
const auth = computed(() => page.props.auth);
const { can } = useWorkspace();

const token = useCsrfToken();
const form = useTemplateRef<HTMLFormElement>('form');

function signOut() {
    form.value?.requestSubmit();
}

// Throws away the key of the encrypted history, so the back button cannot show these pages again.
function forgetHistory() {
    router.clearHistory();
}
</script>

<template>
    <template v-if="auth.user">
        <!-- Signing out ends at the SSO platform, on another site, so it is a plain form. It stands
             outside the menu, which is gone from the page by the time a form in it would be sent. -->
        <form ref="form" method="post" action="/auth/sso-sas/logout" class="hidden" @submit="forgetHistory">
            <input type="hidden" name="_token" :value="token" />
        </form>

        <SidebarMenu>
            <SidebarMenuItem>
                <DropdownMenu>
                    <DropdownMenuTrigger as-child>
                        <SidebarMenuButton size="lg" aria-label="Menu akun">
                            <Avatar aria-hidden="true" class="rounded-lg after:rounded-lg">
                                <AvatarFallback class="rounded-lg font-semibold">
                                    {{ initials(auth.user.name) }}
                                </AvatarFallback>
                            </Avatar>
                            <span class="grid min-w-0 flex-1 text-left leading-tight">
                                <span class="truncate font-medium">{{ auth.user.name }}</span>
                                <span class="truncate text-xs">{{ auth.user.email }}</span>
                            </span>
                            <ChevronsUpDownIcon aria-hidden="true" class="ml-auto" />
                        </SidebarMenuButton>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent side="top" align="start" class="w-56">
                        <template v-if="can('self.view')">
                            <DropdownMenuItem as-child>
                                <Link href="/profile"> <UserRoundIcon aria-hidden="true" /> Profil saya </Link>
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                        </template>
                        <DropdownMenuItem @select="signOut">
                            <LogOutIcon aria-hidden="true" /> Keluar
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            </SidebarMenuItem>
        </SidebarMenu>
    </template>
</template>
