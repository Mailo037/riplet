import type { ReactNode } from 'react';
import { t } from '../i18n';
import { Reveal } from './base';
import { Icon } from './Icon';

type FeatureCardProps = {
  show: boolean;
  onHide: () => void;
  image: string;
  title: string;
  description: string;
  children?: ReactNode;
};

export function FeatureCard({ show, onHide, image, title, description, children }: FeatureCardProps) {
  return <Reveal open={show}>
    <section className={children ? 'nature-card nature-hero' : 'nature-card'} aria-label={title}>
      <img className="nature-card-media" src={image} alt="" />
      <button type="button" className="nature-dismiss" aria-label={t('Hide feature cards')} data-tooltip={t('Hide feature cards')} onClick={onHide}>
        <Icon name="close" size={14} />
      </button>
      <h2>{title}</h2>
      <p>{description}</p>
      {children && <div className="nature-card-actions">{children}</div>}
    </section>
  </Reveal>;
}
