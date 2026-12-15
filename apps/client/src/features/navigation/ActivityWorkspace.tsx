import { useEffect, type PropsWithChildren } from 'react';
import { useGlobalSearchParams, usePathname, useRouter } from 'expo-router';
import { Workspace } from '@mlearn/ui/workspace';
import { useFormFactor } from '@mlearn/ui/form-factor';

type Activity = 'reader' | 'watch' | 'messenger';
const activities: readonly Activity[] = ['reader', 'watch', 'messenger'];
/** The source last open in each activity during this run of the app: navigation memory, not learner state. */
const lastOpen = new Map<Activity, string>();

/** On touch devices the workspace frame carries Home and every destination, so screens drop their own. */
export function useShellNavigation(): boolean {
  return useFormFactor() !== 'desktop';
}

/** Destinations of the touch frame. Activities keep the stack lifetimes Home gives them: one activity is
 * open above the root at a time, and leaving it goes through the same departure as its Home button.
 */
export function ActivityWorkspace({ children }: PropsWithChildren) {
  const router = useRouter();
  const section = usePathname().split('/')[1] || 'home';
  const params = useGlobalSearchParams<{ id?: string; packageId?: string }>();
  const id = typeof params.id === 'string' ? params.id : '';
  const language = typeof params.packageId === 'string' && params.packageId ? { packageId: params.packageId } : {};
  const activity = activities.find(value => value === section);
  useEffect(() => { if (activity && id) lastOpen.set(activity, id); }, [activity, id]);
  // Home and the collections are the root tabs; every other screen sits on the stack above them.
  const onRoot = section === 'home' || section === 'plan' || section === 'knowledge' || section === 'materials';
  const openActivity = (target: Activity) => {
    if (target === activity && !id) return;
    // Pressing the open activity returns to its sources; another activity resumes where it was left.
    const resumed = target === activity ? undefined : lastOpen.get(target);
    const href = { pathname: `/${target}` as const, params: resumed ? { id: resumed } : {} };
    if (onRoot) router.push(href); else router.replace(href);
  };
  const openReview = () => {
    if (section === 'review') return;
    const href = { pathname: '/review' as const, params: language };
    if (onRoot) router.push(href); else router.replace(href);
  };
  const openRoot = (pathname: '/' | '/plan' | '/knowledge' | '/materials') => {
    const href = pathname === '/plan' || pathname === '/knowledge' ? { pathname, params: language } : pathname;
    if (onRoot) router.navigate(href); else router.dismissTo(href);
  };
  return <Workspace tone={section === 'watch' && id ? 'media' : 'content'}
    primary={[
      { id: 'home', label: 'Home', icon: 'home', selected: section === 'home', onPress: () => openRoot('/') },
      { id: 'reader', label: 'Read', icon: 'book', selected: section === 'reader', onPress: () => openActivity('reader') },
      { id: 'watch', label: 'Watch', icon: 'video', selected: section === 'watch', onPress: () => openActivity('watch') },
      { id: 'messenger', label: 'Messenger', icon: 'conversation', selected: section === 'messenger', onPress: () => openActivity('messenger') },
      { id: 'review', label: 'Review', icon: 'review', selected: section === 'review', onPress: openReview },
    ]}
    secondary={[
      { id: 'plan', label: 'Plan', icon: 'plan', selected: section === 'plan', onPress: () => openRoot('/plan') },
      { id: 'knowledge', label: 'Knowledge', icon: 'knowledge', selected: section === 'knowledge', onPress: () => openRoot('/knowledge') },
      { id: 'materials', label: 'Material', icon: 'material', selected: section === 'materials', onPress: () => openRoot('/materials') },
    ]}
    utility={[
      { id: 'settings', label: 'Settings', icon: 'settings', selected: section === 'settings',
        onPress: () => { if (section !== 'settings') router.push('/settings'); } },
    ]}>{children}</Workspace>;
}
