import { useEffect, useRef } from 'react';
import { Animated, Easing, Platform } from 'react-native';

const reducedMotion = () => Platform.OS === 'web' && typeof matchMedia === 'function'
  && matchMedia('(prefers-reduced-motion: reduce)').matches;

/** 1 while off screen, easing to 0 once `active`; a learner who asked for reduced motion starts in place. */
export function useSlideIn(active: boolean): Animated.Value {
  const slide = useRef(new Animated.Value(active && !reducedMotion() ? 1 : 0)).current;
  useEffect(() => {
    if (!active) return;
    const entering = Animated.timing(slide, { toValue: 0, duration: 200, easing: Easing.out(Easing.cubic), useNativeDriver: Platform.OS !== 'web' });
    entering.start();
    return () => entering.stop();
  }, [active, slide]);
  return slide;
}
